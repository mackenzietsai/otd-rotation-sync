//! Pure rotation, geometry, and OTD command math.
//!
//! Nothing in this module touches CoreGraphics or spawns processes, so every
//! branch is deterministic and unit-testable.

/// A display as reported by CoreGraphics (or a unit-test fixture).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DisplayInfo {
    pub id: u32,
    pub vendor: u32,
    pub model: u32,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    /// macOS display rotation in degrees.
    pub rotation: i32,
}

/// Parameters that decide which display is targeted and how the tablet area
/// is computed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GeometryParams {
    /// Explicit target: CoreGraphics display ID, or index into the active list.
    pub display: Option<u32>,
    /// Vendor ID filter when no explicit display is given.
    pub vendor: Option<u32>,
    /// Model ID filter when no explicit display is given.
    pub model: Option<u32>,
    /// Tablet active width in millimetres (landscape orientation).
    pub base_width_mm: f64,
    /// Tablet active height in millimetres (landscape orientation).
    pub base_height_mm: f64,
    /// Extra rotation offset in degrees added to the computed OTD angle.
    pub base_rotation: i32,
}

/// Snapshot of the parameters pushed to OpenTabletDriver.
///
/// Coordinates are stored scaled by 100 so states compare exactly.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TargetState {
    pub w: i64,
    pub h: i64,
    pub cx_x100: i64,
    pub cy_x100: i64,
    pub tw_x100: i64,
    pub th_x100: i64,
    pub otd_rot: i32,
    pub mac_rot: i32,
}

impl TargetState {
    pub fn w_f64(self) -> f64 {
        self.w as f64
    }
    pub fn h_f64(self) -> f64 {
        self.h as f64
    }
    pub fn cx_f64(self) -> f64 {
        self.cx_x100 as f64 / 100.0
    }
    pub fn cy_f64(self) -> f64 {
        self.cy_x100 as f64 / 100.0
    }
    pub fn tw_f64(self) -> f64 {
        self.tw_x100 as f64 / 100.0
    }
    pub fn th_f64(self) -> f64 {
        self.th_x100 as f64 / 100.0
    }
}

/// Normalize any integer angle into the range `[0, 360)`.
pub fn normalize_deg(deg: i32) -> i32 {
    deg.rem_euclid(360)
}

/// Convert a macOS display rotation to the OpenTabletDriver tablet rotation.
///
/// macOS reports the rotation applied to the display; OTD expects the inverse.
/// `base_rotation` is an optional per-tablet offset in degrees.
/// Verified live on a Kamvas Pro 24 (4K): macOS 270 -> OTD 90.
pub fn otd_rotation_from_mac(mac_rot: i32, base_rotation: i32) -> i32 {
    normalize_deg(base_rotation - normalize_deg(mac_rot))
}

/// Physical tablet dimensions `(width, height)` in millimetres for an OTD
/// rotation. Portrait rotations (90 / 270) swap the landscape base axes.
pub fn tablet_dimensions(otd_rot: i32, base_width_mm: f64, base_height_mm: f64) -> (f64, f64) {
    match normalize_deg(otd_rot) {
        90 | 270 => (base_height_mm, base_width_mm),
        _ => (base_width_mm, base_height_mm),
    }
}

/// Pick the target display.
///
/// Precedence: an explicit `--display` value is matched as a CoreGraphics
/// display ID first, then as an index into `displays`. Without an explicit
/// value, the first display matching the vendor/model filters wins.
pub fn select_display<'a>(
    displays: &'a [DisplayInfo],
    display: Option<u32>,
    vendor: Option<u32>,
    model: Option<u32>,
) -> Option<&'a DisplayInfo> {
    if let Some(sel) = display {
        if let Some(d) = displays.iter().find(|d| d.id == sel) {
            return Some(d);
        }
        return displays.get(sel as usize);
    }
    displays
        .iter()
        .find(|d| vendor.map_or(true, |v| d.vendor == v) && model.map_or(true, |m| d.model == m))
}

/// Compute the target OpenTabletDriver state from the active display list.
///
/// Display coordinates are normalized so the top-left-most corner of the
/// combined desktop is the origin `(0, 0)`, matching the existing behavior.
pub fn compute_target_state(
    displays: &[DisplayInfo],
    params: &GeometryParams,
) -> Option<TargetState> {
    let target = select_display(displays, params.display, params.vendor, params.model)?;

    let min_x = displays.iter().map(|d| d.x).fold(f64::INFINITY, f64::min);
    let min_y = displays.iter().map(|d| d.y).fold(f64::INFINITY, f64::min);

    let mac_rot = normalize_deg(target.rotation);
    let otd_rot = otd_rotation_from_mac(mac_rot, params.base_rotation);
    let (tw, th) = tablet_dimensions(otd_rot, params.base_width_mm, params.base_height_mm);

    let cx = (target.x - min_x) + (target.width / 2.0);
    let cy = (target.y - min_y) + (target.height / 2.0);

    Some(TargetState {
        w: target.width.round() as i64,
        h: target.height.round() as i64,
        cx_x100: (cx * 100.0).round() as i64,
        cy_x100: (cy * 100.0).round() as i64,
        tw_x100: (tw * 100.0).round() as i64,
        th_x100: (th * 100.0).round() as i64,
        otd_rot,
        mac_rot,
    })
}

/// Format a millimetre value the way the OTD console expects it.
pub fn format_mm(v: f64) -> String {
    let s = format!("{v}");
    if s == "-0" {
        "0".to_string()
    } else {
        s
    }
}

/// Build the exact OTD console command sequences for a target state.
///
/// The tablet-area center stays at the midpoint of the landscape base
/// dimensions; only width/height swap on portrait rotations.
pub fn build_otd_commands(
    tablet: &str,
    state: &TargetState,
    base_width_mm: f64,
    base_height_mm: f64,
) -> Vec<Vec<String>> {
    let tcx = base_width_mm / 2.0;
    let tcy = base_height_mm / 2.0;
    vec![
        vec![
            "setdisplayarea".to_string(),
            tablet.to_string(),
            format_mm(state.w_f64()),
            format_mm(state.h_f64()),
            format_mm(state.cx_f64()),
            format_mm(state.cy_f64()),
        ],
        vec![
            "settabletarea".to_string(),
            tablet.to_string(),
            format_mm(state.tw_f64()),
            format_mm(state.th_f64()),
            format_mm(tcx),
            format_mm(tcy),
            state.otd_rot.to_string(),
        ],
        vec!["savedefaultsettings".to_string()],
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: f64 = 526.85;
    const H: f64 = 296.35;

    fn default_params() -> GeometryParams {
        GeometryParams {
            display: None,
            vendor: Some(0x2034),
            model: Some(0x2380),
            base_width_mm: W,
            base_height_mm: H,
            base_rotation: 0,
        }
    }

    fn main_display(id: u32, x: f64, y: f64, w: f64, h: f64, rot: i32) -> DisplayInfo {
        DisplayInfo {
            id,
            vendor: 0x10ac,
            model: 0xa0c1,
            x,
            y,
            width: w,
            height: h,
            rotation: rot,
        }
    }

    fn kamvas(id: u32, x: f64, y: f64, w: f64, h: f64, rot: i32) -> DisplayInfo {
        DisplayInfo {
            id,
            vendor: 0x2034,
            model: 0x2380,
            x,
            y,
            width: w,
            height: h,
            rotation: rot,
        }
    }

    // ---- rotation angle normalization ----

    #[test]
    fn normalize_deg_covers_positive_values() {
        assert_eq!(normalize_deg(0), 0);
        assert_eq!(normalize_deg(90), 90);
        assert_eq!(normalize_deg(180), 180);
        assert_eq!(normalize_deg(270), 270);
        assert_eq!(normalize_deg(359), 359);
        assert_eq!(normalize_deg(360), 0);
        assert_eq!(normalize_deg(450), 90);
        assert_eq!(normalize_deg(720), 0);
    }

    #[test]
    fn normalize_deg_covers_negative_values() {
        assert_eq!(normalize_deg(-1), 359);
        assert_eq!(normalize_deg(-90), 270);
        assert_eq!(normalize_deg(-180), 180);
        assert_eq!(normalize_deg(-360), 0);
        assert_eq!(normalize_deg(-450), 270);
    }

    #[test]
    fn otd_rotation_is_inverse_of_macos_rotation() {
        assert_eq!(otd_rotation_from_mac(0, 0), 0);
        assert_eq!(otd_rotation_from_mac(90, 0), 270);
        assert_eq!(otd_rotation_from_mac(180, 0), 180);
        assert_eq!(otd_rotation_from_mac(270, 0), 90);
    }

    #[test]
    fn otd_rotation_normalizes_unnormalized_mac_angles() {
        assert_eq!(otd_rotation_from_mac(630, 0), 90);
        assert_eq!(otd_rotation_from_mac(-90, 0), 90);
        assert_eq!(otd_rotation_from_mac(360, 0), 0);
    }

    #[test]
    fn otd_rotation_applies_base_rotation_offset() {
        assert_eq!(otd_rotation_from_mac(0, 90), 90);
        assert_eq!(otd_rotation_from_mac(270, 180), 270);
        assert_eq!(otd_rotation_from_mac(90, -90), 180);
        assert_eq!(otd_rotation_from_mac(270, 360), 90);
        assert_eq!(otd_rotation_from_mac(0, 720), 0);
    }

    // ---- portrait / landscape dimension swap ----

    #[test]
    fn tablet_dimensions_landscape_keeps_axes() {
        assert_eq!(tablet_dimensions(0, W, H), (W, H));
        assert_eq!(tablet_dimensions(180, W, H), (W, H));
        assert_eq!(tablet_dimensions(360, W, H), (W, H));
    }

    #[test]
    fn tablet_dimensions_portrait_swaps_axes() {
        assert_eq!(tablet_dimensions(90, W, H), (H, W));
        assert_eq!(tablet_dimensions(270, W, H), (H, W));
        assert_eq!(tablet_dimensions(450, W, H), (H, W));
        assert_eq!(tablet_dimensions(-90, W, H), (H, W));
    }

    #[test]
    fn tablet_dimensions_works_for_arbitrary_base_sizes() {
        assert_eq!(tablet_dimensions(0, 400.0, 250.0), (400.0, 250.0));
        assert_eq!(tablet_dimensions(90, 400.0, 250.0), (250.0, 400.0));
        assert_eq!(tablet_dimensions(180, 400.0, 250.0), (400.0, 250.0));
        assert_eq!(tablet_dimensions(270, 400.0, 250.0), (250.0, 400.0));
    }

    // ---- display selection ----

    #[test]
    fn select_display_matches_vendor_and_model() {
        let displays = [
            main_display(1, 0.0, 0.0, 2560.0, 1440.0, 0),
            kamvas(7, -1080.0, 0.0, 1080.0, 1920.0, 270),
        ];
        let d = select_display(&displays, None, Some(0x2034), Some(0x2380)).unwrap();
        assert_eq!(d.id, 7);
    }

    #[test]
    fn select_display_explicit_id_beats_vendor_model() {
        let displays = [
            main_display(1, 0.0, 0.0, 2560.0, 1440.0, 0),
            kamvas(7, -1080.0, 0.0, 1080.0, 1920.0, 270),
        ];
        let d = select_display(&displays, Some(1), Some(0x2034), Some(0x2380)).unwrap();
        assert_eq!(d.id, 1);
    }

    #[test]
    fn select_display_falls_back_to_index_when_no_id_matches() {
        let displays = [
            main_display(5, 0.0, 0.0, 2560.0, 1440.0, 0),
            kamvas(9, -1080.0, 0.0, 1080.0, 1920.0, 270),
        ];
        // Display id 1 does not exist, so 1 is treated as list index 1.
        let d = select_display(&displays, Some(1), None, None).unwrap();
        assert_eq!(d.id, 9);
        // Display id 5 exists, so it wins over index semantics.
        let d = select_display(&displays, Some(5), None, None).unwrap();
        assert_eq!(d.id, 5);
    }

    #[test]
    fn select_display_none_when_index_out_of_range() {
        let displays = [main_display(5, 0.0, 0.0, 2560.0, 1440.0, 0)];
        assert!(select_display(&displays, Some(3), None, None).is_none());
    }

    #[test]
    fn select_display_none_when_vendor_model_do_not_match() {
        let displays = [main_display(1, 0.0, 0.0, 2560.0, 1440.0, 0)];
        assert!(select_display(&displays, None, Some(0x2034), Some(0x2380)).is_none());
    }

    #[test]
    fn select_display_wildcard_vendor_or_model() {
        let displays = [kamvas(7, 0.0, 0.0, 1080.0, 1920.0, 0)];
        assert!(select_display(&displays, None, Some(0x2034), None).is_some());
        assert!(select_display(&displays, None, None, Some(0x2380)).is_some());
        assert!(select_display(&displays, None, None, None).is_some());
    }

    // ---- target state computation ----

    #[test]
    fn compute_target_state_portrait_left_of_main() {
        let displays = [
            main_display(1, 0.0, 0.0, 2560.0, 1440.0, 0),
            kamvas(7, -1080.0, 0.0, 1080.0, 1920.0, 270),
        ];
        let state = compute_target_state(&displays, &default_params()).unwrap();
        assert_eq!(
            state,
            TargetState {
                w: 1080,
                h: 1920,
                cx_x100: 54_000,
                cy_x100: 96_000,
                tw_x100: 29_635,
                th_x100: 52_685,
                otd_rot: 90,
                mac_rot: 270,
            }
        );
    }

    #[test]
    fn compute_target_state_landscape_right_of_main() {
        let displays = [
            main_display(1, 0.0, 0.0, 2560.0, 1440.0, 0),
            kamvas(7, 2560.0, 0.0, 3840.0, 2160.0, 0),
        ];
        let state = compute_target_state(&displays, &default_params()).unwrap();
        assert_eq!(
            state,
            TargetState {
                w: 3840,
                h: 2160,
                cx_x100: 448_000,
                cy_x100: 108_000,
                tw_x100: 52_685,
                th_x100: 29_635,
                otd_rot: 0,
                mac_rot: 0,
            }
        );
    }

    #[test]
    fn compute_target_state_normalizes_negative_origins() {
        let displays = [
            main_display(1, 0.0, 0.0, 2560.0, 1440.0, 0),
            kamvas(7, -1920.0, -1080.0, 1080.0, 1920.0, 90),
        ];
        let state = compute_target_state(&displays, &default_params()).unwrap();
        assert_eq!(state.cx_x100, 54_000);
        assert_eq!(state.cy_x100, 96_000);
        assert_eq!(state.mac_rot, 90);
        assert_eq!(state.otd_rot, 270);
        assert_eq!(state.tw_x100, 29_635);
        assert_eq!(state.th_x100, 52_685);
    }

    #[test]
    fn compute_target_state_respects_base_rotation() {
        let displays = [kamvas(7, 0.0, 0.0, 1920.0, 1080.0, 0)];
        let mut params = default_params();
        params.base_rotation = 90;
        let state = compute_target_state(&displays, &params).unwrap();
        assert_eq!(state.mac_rot, 0);
        assert_eq!(state.otd_rot, 90);
        // otd_rot 90 => swapped dims
        assert_eq!(state.tw_x100, 29_635);
        assert_eq!(state.th_x100, 52_685);

        params.base_rotation = 180;
        let state = compute_target_state(&displays, &params).unwrap();
        assert_eq!(state.otd_rot, 180);
        assert_eq!(state.tw_x100, 52_685);
        assert_eq!(state.th_x100, 29_635);
    }

    #[test]
    fn compute_target_state_uses_custom_base_dimensions() {
        let displays = [kamvas(7, 0.0, 0.0, 1920.0, 1080.0, 0)];
        let mut params = default_params();
        params.base_width_mm = 400.0;
        params.base_height_mm = 250.0;
        let state = compute_target_state(&displays, &params).unwrap();
        assert_eq!(state.tw_x100, 40_000);
        assert_eq!(state.th_x100, 25_000);
    }

    #[test]
    fn compute_target_state_returns_none_when_no_display() {
        assert!(compute_target_state(&[], &default_params()).is_none());
        let displays = [main_display(1, 0.0, 0.0, 2560.0, 1440.0, 0)];
        assert!(compute_target_state(&displays, &default_params()).is_none());
    }

    #[test]
    fn compute_target_state_explicit_display_by_id() {
        let displays = [
            main_display(1, 0.0, 0.0, 2560.0, 1440.0, 0),
            kamvas(7, -1080.0, 0.0, 1080.0, 1920.0, 270),
        ];
        let mut params = default_params();
        params.display = Some(1);
        let state = compute_target_state(&displays, &params).unwrap();
        assert_eq!(state.w, 2560);
        assert_eq!(state.h, 1440);
        assert_eq!(state.cx_x100, 236_000);
        assert_eq!(state.cy_x100, 72_000);
        assert_eq!(state.mac_rot, 0);
    }

    #[test]
    fn compute_target_state_explicit_display_by_index() {
        let displays = [
            main_display(5, 0.0, 0.0, 2560.0, 1440.0, 0),
            kamvas(9, -1080.0, 0.0, 1080.0, 1920.0, 270),
        ];
        let mut params = default_params();
        params.display = Some(1); // no display has id 1 -> index 1 -> display 9
        let state = compute_target_state(&displays, &params).unwrap();
        assert_eq!(state.w, 1080);
        assert_eq!(state.otd_rot, 90);
    }

    #[test]
    fn compute_target_state_custom_vendor_model_filters() {
        let custom = DisplayInfo {
            id: 3,
            vendor: 0x256c,
            model: 0x006d,
            x: 100.0,
            y: 50.0,
            width: 1920.0,
            height: 1080.0,
            rotation: 180,
        };
        let displays = [main_display(1, 0.0, 0.0, 2560.0, 1440.0, 0), custom];
        let mut params = default_params();
        params.vendor = Some(0x256c);
        params.model = Some(0x006d);
        let state = compute_target_state(&displays, &params).unwrap();
        assert_eq!(state.w, 1920);
        assert_eq!(state.h, 1080);
        assert_eq!(state.mac_rot, 180);
        assert_eq!(state.otd_rot, 180);
        assert_eq!(state.cx_x100, 106_000);
        assert_eq!(state.cy_x100, 59_000);
    }

    // ---- command building / formatting ----

    #[test]
    fn format_mm_prints_shortest_decimal() {
        assert_eq!(format_mm(1080.0), "1080");
        assert_eq!(format_mm(526.85), "526.85");
        assert_eq!(format_mm(263.425), "263.425");
        assert_eq!(format_mm(148.175), "148.175");
        assert_eq!(format_mm(0.0), "0");
        assert_eq!(format_mm(-0.0), "0");
    }

    #[test]
    fn build_otd_commands_portrait_exact_sequence() {
        let state = TargetState {
            w: 1080,
            h: 1920,
            cx_x100: 54_000,
            cy_x100: 96_000,
            tw_x100: 29_635,
            th_x100: 52_685,
            otd_rot: 90,
            mac_rot: 270,
        };
        let commands = build_otd_commands("Test Tablet", &state, W, H);
        assert_eq!(
            commands,
            vec![
                vec![
                    "setdisplayarea",
                    "Test Tablet",
                    "1080",
                    "1920",
                    "540",
                    "960"
                ]
                .into_iter()
                .map(String::from)
                .collect::<Vec<_>>(),
                vec![
                    "settabletarea",
                    "Test Tablet",
                    "296.35",
                    "526.85",
                    "263.425",
                    "148.175",
                    "90"
                ]
                .into_iter()
                .map(String::from)
                .collect::<Vec<_>>(),
                vec!["savedefaultsettings".to_string()],
            ]
        );
    }

    #[test]
    fn build_otd_commands_landscape_has_no_swap() {
        let state = TargetState {
            w: 3840,
            h: 2160,
            cx_x100: 448_000,
            cy_x100: 108_000,
            tw_x100: 52_685,
            th_x100: 29_635,
            otd_rot: 0,
            mac_rot: 0,
        };
        let commands = build_otd_commands("T", &state, W, H);
        assert_eq!(commands.len(), 3);
        assert_eq!(
            commands[1],
            vec![
                "settabletarea",
                "T",
                "526.85",
                "296.35",
                "263.425",
                "148.175",
                "0"
            ]
            .into_iter()
            .map(String::from)
            .collect::<Vec<_>>()
        );
        assert_eq!(commands[2], vec!["savedefaultsettings".to_string()]);
    }

    #[test]
    fn build_otd_commands_custom_dimensions_center() {
        let state = TargetState {
            w: 1920,
            h: 1080,
            cx_x100: 96_000,
            cy_x100: 54_000,
            tw_x100: 25_000,
            th_x100: 40_000,
            otd_rot: 270,
            mac_rot: 90,
        };
        let commands = build_otd_commands("Custom", &state, 400.0, 250.0);
        assert_eq!(
            commands[1],
            vec!["settabletarea", "Custom", "250", "400", "200", "125", "270"]
                .into_iter()
                .map(String::from)
                .collect::<Vec<_>>()
        );
    }
}
