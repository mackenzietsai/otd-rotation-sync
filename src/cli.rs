//! Zero-dependency CLI flag parsing, defaults, and path resolution.

use std::path::{Path, PathBuf};

/// Default display vendor ID (Huion).
pub const DEFAULT_VENDOR: u32 = 0x2034;
/// Default display model ID (Kamvas Pro 24 4K).
pub const DEFAULT_MODEL: u32 = 0x2380;
/// Default OTD tablet name matching the default vendor/model.
pub const DEFAULT_TABLET: &str = "Huion Kamvas Pro 24 (4K)";
pub const DEFAULT_DEBOUNCE_MS: u64 = 350;
/// Tablet active width in millimetres, landscape orientation.
pub const DEFAULT_BASE_WIDTH_MM: f64 = 526.85;
/// Tablet active height in millimetres, landscape orientation.
pub const DEFAULT_BASE_HEIGHT_MM: f64 = 296.35;
pub const DEFAULT_BASE_ROTATION: i32 = 0;
/// Name of the OTD console executable searched for in standard locations.
pub const OTD_CONSOLE_BINARY: &str = "OpenTabletDriver.Console";

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub once: bool,
    pub dry_run: bool,
    pub list_displays: bool,
    pub display: Option<u32>,
    pub vendor: Option<u32>,
    pub model: Option<u32>,
    pub otd_console: Option<PathBuf>,
    pub tablet: String,
    pub debounce_ms: u64,
    pub base_width_mm: f64,
    pub base_height_mm: f64,
    pub base_rotation: i32,
    pub log_file: Option<PathBuf>,
    pub no_log: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            once: false,
            dry_run: false,
            list_displays: false,
            display: None,
            vendor: Some(DEFAULT_VENDOR),
            model: Some(DEFAULT_MODEL),
            otd_console: None,
            tablet: DEFAULT_TABLET.to_string(),
            debounce_ms: DEFAULT_DEBOUNCE_MS,
            base_width_mm: DEFAULT_BASE_WIDTH_MM,
            base_height_mm: DEFAULT_BASE_HEIGHT_MM,
            base_rotation: DEFAULT_BASE_ROTATION,
            log_file: None,
            no_log: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Run(Config),
    Help,
    Version,
}

/// Parse a decimal or `0x`-prefixed hex `u32`.
pub fn parse_u32_auto(s: &str) -> Result<u32, String> {
    let t = s.trim();
    if let Some(hex) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
        u32::from_str_radix(hex, 16).map_err(|_| format!("invalid hex value '{s}'"))
    } else {
        t.parse::<u32>()
            .map_err(|_| format!("invalid integer '{s}'"))
    }
}

/// Parse a strictly positive, finite floating-point number.
pub fn parse_positive_f64(s: &str, flag: &str) -> Result<f64, String> {
    let v: f64 = s
        .trim()
        .parse()
        .map_err(|_| format!("{flag}: invalid number '{s}'"))?;
    if !v.is_finite() || v <= 0.0 {
        return Err(format!("{flag}: must be a positive number, got '{s}'"));
    }
    Ok(v)
}

fn take_value(
    flag: &str,
    inline: Option<&str>,
    args: &[String],
    i: &mut usize,
) -> Result<String, String> {
    if let Some(v) = inline {
        return Ok(v.to_string());
    }
    *i += 1;
    args.get(*i)
        .cloned()
        .ok_or_else(|| format!("missing value for {flag}"))
}

fn no_inline(flag: &str, inline: Option<&str>) -> Result<(), String> {
    if inline.is_some() {
        return Err(format!("{flag} does not take a value"));
    }
    Ok(())
}

/// Parse command-line arguments (excluding argv[0]).
pub fn parse_args<I, S>(args: I) -> Result<Action, String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let args: Vec<String> = args.into_iter().map(|s| s.as_ref().to_string()).collect();
    let mut cfg = Config::default();
    let mut i = 0usize;

    while i < args.len() {
        let raw = &args[i];
        let (flag, inline) = match raw.split_once('=') {
            Some((f, v)) if f.starts_with("--") => (f, Some(v)),
            _ => (raw.as_str(), None),
        };

        match flag {
            "-h" | "--help" => return Ok(Action::Help),
            "-V" | "--version" => return Ok(Action::Version),
            "--once" => {
                no_inline(flag, inline)?;
                cfg.once = true;
            }
            "--dry-run" => {
                no_inline(flag, inline)?;
                cfg.dry_run = true;
            }
            "--list-displays" => {
                no_inline(flag, inline)?;
                cfg.list_displays = true;
            }
            "--no-log" => {
                no_inline(flag, inline)?;
                cfg.no_log = true;
            }
            "--display" => {
                let v = take_value(flag, inline, &args, &mut i)?;
                cfg.display = Some(parse_u32_auto(&v).map_err(|e| format!("--display: {e}"))?);
            }
            "--vendor" => {
                let v = take_value(flag, inline, &args, &mut i)?;
                cfg.vendor = Some(parse_u32_auto(&v).map_err(|e| format!("--vendor: {e}"))?);
            }
            "--model" => {
                let v = take_value(flag, inline, &args, &mut i)?;
                cfg.model = Some(parse_u32_auto(&v).map_err(|e| format!("--model: {e}"))?);
            }
            "--otd-console" => {
                let v = take_value(flag, inline, &args, &mut i)?;
                if v.trim().is_empty() {
                    return Err("--otd-console: path must not be empty".to_string());
                }
                cfg.otd_console = Some(PathBuf::from(v));
            }
            "--tablet" => {
                let v = take_value(flag, inline, &args, &mut i)?;
                if v.trim().is_empty() {
                    return Err("--tablet: name must not be empty".to_string());
                }
                cfg.tablet = v;
            }
            "--debounce-ms" => {
                let v = take_value(flag, inline, &args, &mut i)?;
                cfg.debounce_ms = v
                    .trim()
                    .parse::<u64>()
                    .map_err(|_| format!("--debounce-ms: invalid milliseconds '{v}'"))?;
            }
            "--base-width" => {
                let v = take_value(flag, inline, &args, &mut i)?;
                cfg.base_width_mm = parse_positive_f64(&v, "--base-width")?;
            }
            "--base-height" => {
                let v = take_value(flag, inline, &args, &mut i)?;
                cfg.base_height_mm = parse_positive_f64(&v, "--base-height")?;
            }
            "--base-rotation" => {
                let v = take_value(flag, inline, &args, &mut i)?;
                cfg.base_rotation = v
                    .trim()
                    .parse::<i32>()
                    .map_err(|_| format!("--base-rotation: invalid degrees '{v}'"))?;
            }
            "--log-file" => {
                let v = take_value(flag, inline, &args, &mut i)?;
                if v.trim().is_empty() {
                    return Err("--log-file: path must not be empty".to_string());
                }
                cfg.log_file = Some(PathBuf::from(v));
            }
            other => return Err(format!("unknown argument '{other}'")),
        }
        i += 1;
    }

    Ok(Action::Run(cfg))
}

/// Search `path_env` (colon-separated like `PATH`) for `binary`.
pub fn find_in_path(
    binary: &str,
    path_env: Option<&str>,
    is_file: &dyn Fn(&Path) -> bool,
) -> Option<PathBuf> {
    let path_env = path_env?;
    for dir in path_env.split(':') {
        if dir.is_empty() {
            continue;
        }
        let candidate = Path::new(dir).join(binary);
        if is_file(&candidate) {
            return Some(candidate);
        }
    }
    None
}

/// Resolve the OpenTabletDriver.Console executable.
///
/// Precedence: explicit `--otd-console` (returned as-is; caller validates),
/// `$OTD_CONSOLE` (only if it exists), the standard macOS app bundles, then
/// `PATH` lookup for `OpenTabletDriver.Console`.
pub fn resolve_otd_console(
    explicit: Option<&Path>,
    env_console: Option<&str>,
    home_dir: Option<&Path>,
    path_env: Option<&str>,
    is_file: &dyn Fn(&Path) -> bool,
) -> Option<PathBuf> {
    if let Some(p) = explicit {
        return Some(p.to_path_buf());
    }
    if let Some(v) = env_console {
        let trimmed = v.trim();
        if !trimmed.is_empty() {
            let p = PathBuf::from(trimmed);
            if is_file(&p) {
                return Some(p);
            }
        }
    }
    let system_bundle =
        PathBuf::from("/Applications/OpenTabletDriver.app/Contents/MacOS").join(OTD_CONSOLE_BINARY);
    if is_file(&system_bundle) {
        return Some(system_bundle);
    }
    if let Some(home) = home_dir {
        let user_bundle = home
            .join("Applications/OpenTabletDriver.app/Contents/MacOS")
            .join(OTD_CONSOLE_BINARY);
        if is_file(&user_bundle) {
            return Some(user_bundle);
        }
    }
    find_in_path(OTD_CONSOLE_BINARY, path_env, is_file)
}

/// Resolve the log file path.
///
/// `--no-log` disables logging entirely; `--log-file` wins when given;
/// otherwise logs go to `~/Library/Logs/otd-rotation-sync.log`.
pub fn resolve_log_path(
    no_log: bool,
    explicit: Option<&Path>,
    home_dir: Option<&Path>,
) -> Option<PathBuf> {
    if no_log {
        return None;
    }
    if let Some(p) = explicit {
        return Some(p.to_path_buf());
    }
    home_dir.map(|h| h.join("Library/Logs/otd-rotation-sync.log"))
}

pub fn help_text() -> String {
    format!(
        "otd-rotation-sync {version}
Keep OpenTabletDriver's display area and tablet area in sync with macOS display rotation.

USAGE:
    otd-rotation-sync [OPTIONS]

OPTIONS:
    -h, --help                 Print this help and exit
    -V, --version              Print version and exit
        --once                 Sync once and exit (exit code 0 on success)
        --dry-run              Print computed values and OTD commands without running them
        --list-displays        List active displays and exit
        --display <id|index>   Target display: CoreGraphics display ID, or index in
                               --list-displays (default: match --vendor/--model)
        --vendor <u32>         Display vendor ID filter, decimal or 0x hex (default: 0x{vendor:04x})
        --model <u32>          Display model ID filter, decimal or 0x hex (default: 0x{model:04x})
        --tablet <name>        OTD tablet name (default: \"{tablet}\")
        --otd-console <path>   Path to OpenTabletDriver.Console (default: $OTD_CONSOLE,
                               the standard OpenTabletDriver.app bundle, or PATH)
        --debounce-ms <ms>     Delay after display reconfiguration before syncing (default: {debounce})
        --base-width <mm>      Tablet active width, landscape (default: {width})
        --base-height <mm>     Tablet active height, landscape (default: {height})
        --base-rotation <deg>  Extra rotation offset added to the OTD angle (default: {rotation})
        --log-file <path>      Log file path (default: ~/Library/Logs/otd-rotation-sync.log)
        --no-log               Disable file logging (stdout still prints)

EXAMPLES:
    otd-rotation-sync --list-displays
    otd-rotation-sync --display 2 --once
    otd-rotation-sync --vendor 0x{vendor:04x} --model 0x{model:04x} --dry-run
    otd-rotation-sync --base-width 400 --base-height 250 --debounce-ms 500
",
        version = env!("CARGO_PKG_VERSION"),
        vendor = DEFAULT_VENDOR,
        model = DEFAULT_MODEL,
        tablet = DEFAULT_TABLET,
        debounce = DEFAULT_DEBOUNCE_MS,
        width = DEFAULT_BASE_WIDTH_MM,
        height = DEFAULT_BASE_HEIGHT_MM,
        rotation = DEFAULT_BASE_ROTATION,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn no_fs() -> impl Fn(&Path) -> bool {
        |_p: &Path| false
    }

    fn only(paths: &'static [&'static str]) -> impl Fn(&Path) -> bool {
        move |p: &Path| paths.iter().any(|s| Path::new(s) == p)
    }

    // ---- defaults ----

    #[test]
    fn no_args_yields_default_config() {
        let action = parse_args(Vec::<String>::new()).unwrap();
        let cfg = match action {
            Action::Run(c) => c,
            other => panic!("expected Run, got {other:?}"),
        };
        assert_eq!(cfg, Config::default());
        assert!(!cfg.once);
        assert!(!cfg.dry_run);
        assert!(!cfg.list_displays);
        assert_eq!(cfg.display, None);
        assert_eq!(cfg.vendor, Some(0x2034));
        assert_eq!(cfg.model, Some(0x2380));
        assert_eq!(cfg.otd_console, None);
        assert_eq!(cfg.tablet, "Huion Kamvas Pro 24 (4K)");
        assert_eq!(cfg.debounce_ms, 350);
        assert_eq!(cfg.base_width_mm, 526.85);
        assert_eq!(cfg.base_height_mm, 296.35);
        assert_eq!(cfg.base_rotation, 0);
        assert_eq!(cfg.log_file, None);
        assert!(!cfg.no_log);
    }

    // ---- help / version ----

    #[test]
    fn help_and_version_flags() {
        assert_eq!(parse_args(["--help"]).unwrap(), Action::Help);
        assert_eq!(parse_args(["-h"]).unwrap(), Action::Help);
        assert_eq!(parse_args(["--version"]).unwrap(), Action::Version);
        assert_eq!(parse_args(["-V"]).unwrap(), Action::Version);
        // Help short-circuits even if later args are invalid.
        assert_eq!(parse_args(["--help", "--bogus"]).unwrap(), Action::Help);
    }

    #[test]
    fn help_text_lists_all_documented_flags() {
        let h = help_text();
        for flag in [
            "--help",
            "--version",
            "--once",
            "--dry-run",
            "--list-displays",
            "--display",
            "--vendor",
            "--model",
            "--tablet",
            "--otd-console",
            "--debounce-ms",
            "--base-width",
            "--base-height",
            "--base-rotation",
            "--log-file",
            "--no-log",
        ] {
            assert!(h.contains(flag), "help text missing {flag}");
        }
    }

    // ---- value parsing ----

    #[test]
    fn parse_u32_auto_handles_decimal_and_hex() {
        assert_eq!(parse_u32_auto("0x2034").unwrap(), 0x2034);
        assert_eq!(parse_u32_auto("0X2034").unwrap(), 0x2034);
        assert_eq!(parse_u32_auto("8244").unwrap(), 8244);
        assert_eq!(parse_u32_auto(" 42 ").unwrap(), 42);
        assert_eq!(parse_u32_auto("0x0").unwrap(), 0);
        assert!(parse_u32_auto("zz").is_err());
        assert!(parse_u32_auto("0x").is_err());
        assert!(parse_u32_auto("").is_err());
        assert!(parse_u32_auto("-1").is_err());
    }

    #[test]
    fn parse_positive_f64_rejects_non_positive_and_non_finite() {
        assert_eq!(
            parse_positive_f64("526.85", "--base-width").unwrap(),
            526.85
        );
        assert_eq!(parse_positive_f64(" 1 ", "--base-width").unwrap(), 1.0);
        assert!(parse_positive_f64("0", "--base-width").is_err());
        assert!(parse_positive_f64("-10", "--base-width").is_err());
        assert!(parse_positive_f64("abc", "--base-width").is_err());
        assert!(parse_positive_f64("NaN", "--base-width").is_err());
        assert!(parse_positive_f64("inf", "--base-width").is_err());
    }

    #[test]
    fn parses_every_flag_in_both_forms() {
        let action = parse_args([
            "--once",
            "--dry-run",
            "--list-displays",
            "--no-log",
            "--display",
            "2",
            "--vendor",
            "0x1234",
            "--model=0xabcd",
            "--otd-console",
            "/opt/otd/OpenTabletDriver.Console",
            "--tablet",
            "Some Tablet",
            "--debounce-ms",
            "500",
            "--base-width=400.5",
            "--base-height",
            "250.25",
            "--base-rotation",
            "-90",
            "--log-file=/tmp/otd.log",
        ])
        .unwrap();
        let cfg = match action {
            Action::Run(c) => c,
            other => panic!("expected Run, got {other:?}"),
        };
        assert!(cfg.once);
        assert!(cfg.dry_run);
        assert!(cfg.list_displays);
        assert!(cfg.no_log);
        assert_eq!(cfg.display, Some(2));
        assert_eq!(cfg.vendor, Some(0x1234));
        assert_eq!(cfg.model, Some(0xabcd));
        assert_eq!(
            cfg.otd_console,
            Some(PathBuf::from("/opt/otd/OpenTabletDriver.Console"))
        );
        assert_eq!(cfg.tablet, "Some Tablet");
        assert_eq!(cfg.debounce_ms, 500);
        assert_eq!(cfg.base_width_mm, 400.5);
        assert_eq!(cfg.base_height_mm, 250.25);
        assert_eq!(cfg.base_rotation, -90);
        assert_eq!(cfg.log_file, Some(PathBuf::from("/tmp/otd.log")));
    }

    #[test]
    fn inline_and_separate_values_are_equivalent() {
        let a = parse_args(["--tablet=Huion Kamvas Pro 16", "--display=7"]).unwrap();
        let b = parse_args(["--tablet", "Huion Kamvas Pro 16", "--display", "7"]).unwrap();
        assert_eq!(a, b);
    }

    #[test]
    fn decimal_and_hex_vendor_model_are_equivalent() {
        let a = parse_args(["--vendor", "0x2034", "--model", "0x2380"]).unwrap();
        let b = parse_args(["--vendor", "8244", "--model", "9088"]).unwrap();
        assert_eq!(a, b);
    }

    #[test]
    fn base_rotation_accepts_negatives_and_overflow_wraps_later() {
        let cfg = match parse_args(["--base-rotation", "-180"]).unwrap() {
            Action::Run(c) => c,
            other => panic!("expected Run, got {other:?}"),
        };
        assert_eq!(cfg.base_rotation, -180);
    }

    // ---- parse errors ----

    #[test]
    fn rejects_unknown_and_positional_arguments() {
        let err = parse_args(["--bogus"]).unwrap_err();
        assert!(err.contains("unknown argument"), "err was: {err}");
        let err = parse_args(["positional"]).unwrap_err();
        assert!(err.contains("unknown argument"), "err was: {err}");
    }

    #[test]
    fn rejects_missing_values() {
        for flag in [
            "--display",
            "--vendor",
            "--model",
            "--otd-console",
            "--tablet",
            "--debounce-ms",
            "--base-width",
            "--base-height",
            "--base-rotation",
            "--log-file",
        ] {
            let err = parse_args([flag]).unwrap_err();
            assert!(err.contains("missing value"), "{flag} err was: {err}");
        }
    }

    #[test]
    fn rejects_invalid_numbers() {
        assert!(parse_args(["--display", "abc"]).is_err());
        assert!(parse_args(["--display", "-1"]).is_err());
        assert!(parse_args(["--vendor", "zz"]).is_err());
        assert!(parse_args(["--model", "0x"]).is_err());
        assert!(parse_args(["--debounce-ms", "abc"]).is_err());
        assert!(parse_args(["--debounce-ms", "-5"]).is_err());
        assert!(parse_args(["--base-width", "0"]).is_err());
        assert!(parse_args(["--base-width", "-10"]).is_err());
        assert!(parse_args(["--base-width", "abc"]).is_err());
        assert!(parse_args(["--base-height", "0"]).is_err());
        assert!(parse_args(["--base-rotation", "abc"]).is_err());
    }

    #[test]
    fn rejects_empty_strings_and_values_for_boolean_flags() {
        assert!(parse_args(["--tablet", ""]).is_err());
        assert!(parse_args(["--tablet="]).is_err());
        assert!(parse_args(["--otd-console="]).is_err());
        assert!(parse_args(["--log-file="]).is_err());
        for flag in ["--once", "--dry-run", "--list-displays", "--no-log"] {
            let err = parse_args([format!("{flag}=1")]).unwrap_err();
            assert!(
                err.contains("does not take a value"),
                "{flag} err was: {err}"
            );
        }
    }

    // ---- console path resolution ----

    #[test]
    fn console_explicit_path_always_wins() {
        let got = resolve_otd_console(
            Some(Path::new("/custom/OpenTabletDriver.Console")),
            Some("/env/OpenTabletDriver.Console"),
            Some(Path::new("/home/user")),
            Some("/usr/local/bin"),
            &only(&[
                "/env/OpenTabletDriver.Console",
                "/Applications/OpenTabletDriver.app/Contents/MacOS/OpenTabletDriver.Console",
            ]),
        );
        assert_eq!(got, Some(PathBuf::from("/custom/OpenTabletDriver.Console")));
    }

    #[test]
    fn console_env_used_when_file_exists() {
        let got = resolve_otd_console(
            None,
            Some("/env/OpenTabletDriver.Console"),
            Some(Path::new("/home/user")),
            None,
            &only(&[
                "/env/OpenTabletDriver.Console",
                "/Applications/OpenTabletDriver.app/Contents/MacOS/OpenTabletDriver.Console",
            ]),
        );
        assert_eq!(got, Some(PathBuf::from("/env/OpenTabletDriver.Console")));
    }

    #[test]
    fn console_env_ignored_when_missing_falls_back_to_bundle() {
        let got = resolve_otd_console(
            None,
            Some("/env/missing"),
            Some(Path::new("/home/user")),
            None,
            &only(&["/Applications/OpenTabletDriver.app/Contents/MacOS/OpenTabletDriver.Console"]),
        );
        assert_eq!(
            got,
            Some(PathBuf::from(
                "/Applications/OpenTabletDriver.app/Contents/MacOS/OpenTabletDriver.Console"
            ))
        );
    }

    #[test]
    fn console_blank_env_is_ignored() {
        let got = resolve_otd_console(
            None,
            Some("   "),
            None,
            None,
            &only(&["/Applications/OpenTabletDriver.app/Contents/MacOS/OpenTabletDriver.Console"]),
        );
        assert_eq!(
            got,
            Some(PathBuf::from(
                "/Applications/OpenTabletDriver.app/Contents/MacOS/OpenTabletDriver.Console"
            ))
        );
    }

    #[test]
    fn console_user_applications_bundle_discovered() {
        let got = resolve_otd_console(
            None,
            None,
            Some(Path::new("/home/user")),
            None,
            &only(&[
                "/home/user/Applications/OpenTabletDriver.app/Contents/MacOS/OpenTabletDriver.Console"
            ]),
        );
        assert_eq!(
            got,
            Some(PathBuf::from(
                "/home/user/Applications/OpenTabletDriver.app/Contents/MacOS/OpenTabletDriver.Console"
            ))
        );
    }

    #[test]
    fn console_path_lookup_as_last_resort() {
        let got = resolve_otd_console(
            None,
            None,
            None,
            Some("/usr/bin:/usr/local/bin"),
            &only(&["/usr/local/bin/OpenTabletDriver.Console"]),
        );
        assert_eq!(
            got,
            Some(PathBuf::from("/usr/local/bin/OpenTabletDriver.Console"))
        );
    }

    #[test]
    fn console_none_when_nothing_found() {
        let got = resolve_otd_console(
            None,
            None,
            Some(Path::new("/home/user")),
            Some("/usr/bin:/usr/local/bin"),
            &no_fs(),
        );
        assert_eq!(got, None);
    }

    #[test]
    fn find_in_path_skips_empty_entries() {
        let got = find_in_path(
            "OpenTabletDriver.Console",
            Some(":/usr/local/bin:"),
            &only(&["/usr/local/bin/OpenTabletDriver.Console"]),
        );
        assert_eq!(
            got,
            Some(PathBuf::from("/usr/local/bin/OpenTabletDriver.Console"))
        );
        assert_eq!(
            find_in_path("OpenTabletDriver.Console", None, &no_fs()),
            None
        );
    }

    // ---- log path resolution ----

    #[test]
    fn log_path_default_under_home() {
        let got = resolve_log_path(false, None, Some(Path::new("/home/user")));
        assert_eq!(
            got,
            Some(PathBuf::from(
                "/home/user/Library/Logs/otd-rotation-sync.log"
            ))
        );
    }

    #[test]
    fn log_path_explicit_overrides_home() {
        let got = resolve_log_path(
            false,
            Some(Path::new("/tmp/custom.log")),
            Some(Path::new("/home/user")),
        );
        assert_eq!(got, Some(PathBuf::from("/tmp/custom.log")));
    }

    #[test]
    fn log_path_no_log_disables_everything() {
        assert_eq!(
            resolve_log_path(
                true,
                Some(Path::new("/tmp/custom.log")),
                Some(Path::new("/home/user"))
            ),
            None
        );
        assert_eq!(
            resolve_log_path(true, None, Some(Path::new("/home/user"))),
            None
        );
    }

    #[test]
    fn log_path_none_without_home() {
        assert_eq!(resolve_log_path(false, None, None), None);
    }
}
