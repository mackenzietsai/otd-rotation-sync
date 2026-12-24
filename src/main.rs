//! otd-rotation-sync: keep OpenTabletDriver's display area and tablet area in
//! sync with macOS display rotation and layout.
//!
//! The process listens for CoreGraphics display reconfiguration callbacks,
//! recomputes the target geometry, and pushes `setdisplayarea` /
//! `settabletarea` / `savedefaultsettings` through OpenTabletDriver.Console.

mod cli;
mod rotation;

use std::ffi::c_void;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use cli::{Action, Config};
use rotation::{
    build_otd_commands, compute_target_state, normalize_deg, DisplayInfo, GeometryParams,
    TargetState,
};

const K_CG_DISPLAY_BEGIN_CONFIG_FLAG: u32 = 1 << 0;

static NEEDS_SYNC: AtomicBool = AtomicBool::new(true);
static LAST_STATE: Mutex<Option<TargetState>> = Mutex::new(None);
static WAITING_LOGGED: AtomicBool = AtomicBool::new(false);
static LOG_PATH: OnceLock<Option<PathBuf>> = OnceLock::new();

#[repr(C)]
#[derive(Clone, Copy)]
struct CGPoint {
    x: f64,
    y: f64,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct CGSize {
    width: f64,
    height: f64,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct CGRect {
    origin: CGPoint,
    size: CGSize,
}

type CFTypeRef = *const c_void;
type CFRunLoopRef = *mut c_void;
type CFStringRef = *const c_void;

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGGetActiveDisplayList(
        max_displays: u32,
        active_displays: *mut u32,
        display_count: *mut u32,
    ) -> i32;
    fn CGDisplayBounds(display: u32) -> CGRect;
    fn CGDisplayRotation(display: u32) -> f64;
    fn CGDisplayVendorNumber(display: u32) -> u32;
    fn CGDisplayModelNumber(display: u32) -> u32;
    fn CGDisplayRegisterReconfigurationCallback(
        callback: extern "C" fn(u32, u32, *mut c_void),
        user_info: *mut c_void,
    ) -> i32;
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    static kCFRunLoopDefaultMode: CFStringRef;
    fn CFRunLoopGetCurrent() -> CFRunLoopRef;
    fn CFRunLoopRunInMode(mode: CFStringRef, seconds: f64, return_after_source_handled: u8) -> i32;
    fn CFRunLoopWakeUp(rl: CFRunLoopRef);
    fn CFRetain(cf: CFTypeRef) -> CFTypeRef;
}

fn log_line(msg: &str) {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let line = format!("[unix:{secs}] {msg}\n");
    print!("{line}");
    if let Some(Some(path)) = LOG_PATH.get() {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(path) {
            let _ = f.write_all(line.as_bytes());
        }
    }
}

fn collect_displays() -> Vec<DisplayInfo> {
    let mut ids = [0u32; 16];
    let mut count: u32 = 0;
    let err = unsafe { CGGetActiveDisplayList(16, ids.as_mut_ptr(), &mut count) };
    if err != 0 {
        return Vec::new();
    }
    let mut displays = Vec::with_capacity(count as usize);
    for &did in &ids[..count as usize] {
        let b = unsafe { CGDisplayBounds(did) };
        let vendor = unsafe { CGDisplayVendorNumber(did) };
        let model = unsafe { CGDisplayModelNumber(did) };
        let rot_raw = unsafe { CGDisplayRotation(did) };
        displays.push(DisplayInfo {
            id: did,
            vendor,
            model,
            x: b.origin.x,
            y: b.origin.y,
            width: b.size.width,
            height: b.size.height,
            rotation: normalize_deg(rot_raw.round() as i32),
        });
    }
    displays
}

fn geometry_from_config(cfg: &Config) -> GeometryParams {
    GeometryParams {
        display: cfg.display,
        vendor: cfg.vendor,
        model: cfg.model,
        base_width_mm: cfg.base_width_mm,
        base_height_mm: cfg.base_height_mm,
        base_rotation: cfg.base_rotation,
    }
}

fn selection_label(cfg: &Config) -> String {
    if let Some(sel) = cfg.display {
        return format!("display id/index {sel}");
    }
    let vendor = cfg
        .vendor
        .map(|v| format!("0x{v:04x}"))
        .unwrap_or_else(|| "any".to_string());
    let model = cfg
        .model
        .map(|m| format!("0x{m:04x}"))
        .unwrap_or_else(|| "any".to_string());
    format!("display vendor={vendor} model={model}")
}

fn print_displays() {
    let displays = collect_displays();
    if displays.is_empty() {
        println!("No active displays reported by CoreGraphics.");
        return;
    }
    println!(
        "{:<4} {:<10} {:<8} {:<8} {:>4}  {}",
        "IDX", "DISPLAY", "VENDOR", "MODEL", "ROT", "BOUNDS"
    );
    for (idx, d) in displays.iter().enumerate() {
        println!(
            "{:<4} {:<10} 0x{:04x}   0x{:04x}   {:>4}  x={} y={} w={} h={}",
            idx, d.id, d.vendor, d.model, d.rotation, d.x, d.y, d.width, d.height
        );
    }
}

fn otd_daemon_running() -> bool {
    Command::new("/usr/bin/pgrep")
        .args(["-x", "OpenTabletDriver.Daemon"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn run_otd(console: &Path, args: &[String]) -> bool {
    match Command::new(console).args(args).output() {
        Ok(out) if out.status.success() => true,
        Ok(out) => {
            let err = String::from_utf8_lossy(&out.stderr);
            let stdout = String::from_utf8_lossy(&out.stdout);
            let detail = if !err.trim().is_empty() {
                err.trim()
            } else {
                stdout.trim()
            };
            log_line(&format!(
                "ERROR running {:?}: rc={:?} {}",
                args,
                out.status.code(),
                detail
            ));
            false
        }
        Err(e) => {
            log_line(&format!("ERROR spawning {:?}: {}", args, e));
            false
        }
    }
}

fn sync_if_needed(cfg: &Config, console: &Path, force_apply: bool) -> bool {
    let displays = collect_displays();
    let geo = geometry_from_config(cfg);
    let state = match compute_target_state(&displays, &geo) {
        Some(s) => s,
        None => {
            if !WAITING_LOGGED.swap(true, Ordering::SeqCst) {
                log_line(&format!("{} not active; waiting...", selection_label(cfg)));
            }
            return false;
        }
    };

    if !otd_daemon_running() {
        if !WAITING_LOGGED.swap(true, Ordering::SeqCst) {
            log_line("OpenTabletDriver.Daemon not running; waiting...");
        }
        return false;
    }

    WAITING_LOGGED.store(false, Ordering::SeqCst);

    if !force_apply {
        if let Ok(guard) = LAST_STATE.lock() {
            if *guard == Some(state) {
                return true;
            }
        }
    }

    let commands = build_otd_commands(&cfg.tablet, &state, cfg.base_width_mm, cfg.base_height_mm);
    let ok = commands.iter().all(|args| run_otd(console, args));

    if ok {
        if let Ok(mut guard) = LAST_STATE.lock() {
            *guard = Some(state);
        }
        log_line(&format!(
            "SYNCED mac_rot={}° -> display=[{}x{}@<{},{}>] tablet=[{}x{}@<{},{}>:{}°]",
            state.mac_rot,
            state.w_f64(),
            state.h_f64(),
            state.cx_f64(),
            state.cy_f64(),
            state.tw_f64(),
            state.th_f64(),
            cfg.base_width_mm / 2.0,
            cfg.base_height_mm / 2.0,
            state.otd_rot
        ));
    }
    ok
}

fn run_dry_run(cfg: &Config, console: Option<&Path>) -> i32 {
    let displays = collect_displays();
    let geo = geometry_from_config(cfg);
    println!(
        "otd-console: {}",
        console
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "(not found)".to_string())
    );
    println!("otd-daemon-running: {}", otd_daemon_running());
    match compute_target_state(&displays, &geo) {
        None => {
            println!("no matching display active ({})", selection_label(cfg));
            1
        }
        Some(state) => {
            println!(
                "target: mac_rot={}° -> display=[{}x{}@<{},{}>] tablet=[{}x{}@<{},{}>:{}°]",
                state.mac_rot,
                state.w_f64(),
                state.h_f64(),
                state.cx_f64(),
                state.cy_f64(),
                state.tw_f64(),
                state.th_f64(),
                cfg.base_width_mm / 2.0,
                cfg.base_height_mm / 2.0,
                state.otd_rot
            );
            for args in
                build_otd_commands(&cfg.tablet, &state, cfg.base_width_mm, cfg.base_height_mm)
            {
                println!("would run: {}", args.join(" "));
            }
            0
        }
    }
}

extern "C" fn display_reconfig_cb(_display: u32, flags: u32, user_info: *mut c_void) {
    if (flags & K_CG_DISPLAY_BEGIN_CONFIG_FLAG) != 0 {
        return;
    }
    NEEDS_SYNC.store(true, Ordering::SeqCst);
    if !user_info.is_null() {
        unsafe {
            CFRunLoopWakeUp(user_info);
        }
    }
}

fn main() {
    let action = match cli::parse_args(std::env::args().skip(1)) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("error: {e}");
            eprintln!("Run 'otd-rotation-sync --help' for usage.");
            std::process::exit(2);
        }
    };

    let cfg = match action {
        Action::Help => {
            println!("{}", cli::help_text());
            std::process::exit(0);
        }
        Action::Version => {
            println!("otd-rotation-sync {}", env!("CARGO_PKG_VERSION"));
            std::process::exit(0);
        }
        Action::Run(cfg) => cfg,
    };

    if cfg.list_displays {
        print_displays();
        std::process::exit(0);
    }

    let home_dir = std::env::var_os("HOME").map(PathBuf::from);
    let log_path = cli::resolve_log_path(cfg.no_log, cfg.log_file.as_deref(), home_dir.as_deref());
    let _ = LOG_PATH.set(log_path);

    let env_console = std::env::var("OTD_CONSOLE").ok();
    let path_env = std::env::var("PATH").ok();
    let resolved_console = cli::resolve_otd_console(
        cfg.otd_console.as_deref(),
        env_console.as_deref(),
        home_dir.as_deref(),
        path_env.as_deref(),
        &|p: &Path| p.is_file(),
    );

    if cfg.dry_run {
        std::process::exit(run_dry_run(&cfg, resolved_console.as_deref()));
    }

    let console = match resolved_console {
        Some(p) if p.is_file() => p,
        Some(p) => {
            let msg = format!("OpenTabletDriver.Console not found at {}", p.display());
            eprintln!("error: {msg}");
            log_line(&format!("ERROR: {msg}"));
            std::process::exit(2);
        }
        None => {
            let msg = "OpenTabletDriver.Console not found; pass --otd-console <path> or install OpenTabletDriver";
            eprintln!("error: {msg}");
            log_line(&format!("ERROR: {msg}"));
            std::process::exit(2);
        }
    };

    if cfg.once {
        let ok = sync_if_needed(&cfg, &console, true);
        std::process::exit(if ok { 0 } else { 1 });
    }

    log_line(
        "Started otd-rotation-sync (event-driven via CGDisplayRegisterReconfigurationCallback)",
    );
    let rl = unsafe {
        let current = CFRunLoopGetCurrent();
        CFRetain(current as CFTypeRef);
        current
    };

    let reg = unsafe { CGDisplayRegisterReconfigurationCallback(display_reconfig_cb, rl) };
    if reg != 0 {
        log_line(&format!(
            "WARN: CGDisplayRegisterReconfigurationCallback returned {reg}"
        ));
    }

    // Initial sync immediately on launch.
    if NEEDS_SYNC.swap(false, Ordering::SeqCst) {
        let _ = sync_if_needed(&cfg, &console, true);
    }

    loop {
        // Sleep inside the macOS CoreFoundation RunLoop (zero busy polling).
        unsafe {
            CFRunLoopRunInMode(kCFRunLoopDefaultMode, 30.0, 0);
        }
        if NEEDS_SYNC.swap(false, Ordering::SeqCst) {
            // Short debounce so macOS finishes updating display bounds & rotation.
            std::thread::sleep(Duration::from_millis(cfg.debounce_ms));
            let _ = sync_if_needed(&cfg, &console, false);
        }
    }
}
