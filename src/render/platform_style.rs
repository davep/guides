//! Platform-native UI chrome styling (typography scale, corner radii, and
//! operating-system accent / selection colours) applied cleanly to both Light
//! and Dark themes without touching Norton Guide entry rendering.

use egui::{
    Color32, Context, CornerRadius, FontFamily, FontId, Response, Stroke, StrokeKind, Style,
    TextStyle, Theme, Ui,
};

// macOS Human Interface Guidelines chrome constants & fallback accents
#[cfg(target_os = "macos")]
const MACOS_DARK_ACCENT_FALLBACK: Color32 = Color32::from_rgb(0x0A, 0x84, 0xFF);
#[cfg(target_os = "macos")]
const MACOS_DARK_SELECTION_BG_FALLBACK: Color32 = Color32::from_rgb(0x00, 0x58, 0xD0);
#[cfg(target_os = "macos")]
const MACOS_DARK_WINDOW_FILL: Color32 = Color32::from_rgb(0x1E, 0x1E, 0x1E);
#[cfg(target_os = "macos")]
const MACOS_DARK_PANEL_FILL: Color32 = Color32::from_rgb(0x25, 0x25, 0x26);

#[cfg(target_os = "macos")]
const MACOS_LIGHT_ACCENT_FALLBACK: Color32 = Color32::from_rgb(0x00, 0x7A, 0xFF);
#[cfg(target_os = "macos")]
const MACOS_LIGHT_SELECTION_BG_FALLBACK: Color32 = Color32::from_rgb(0x00, 0x63, 0xE1);
#[cfg(target_os = "macos")]
const MACOS_LIGHT_WINDOW_FILL: Color32 = Color32::from_rgb(0xF6, 0xF6, 0xF7);
#[cfg(target_os = "macos")]
const MACOS_LIGHT_PANEL_FILL: Color32 = Color32::from_rgb(0xF2, 0xF2, 0xF4);

/// Near-black ink used for selection labels on bright OS accent colours (e.g. yellow).
const DARK_SELECTION_INK: Color32 = Color32::from_gray(20);

/// Luminance threshold above which dark ink is chosen over white for selection bars.
const SELECTION_LIGHT_LUMINANCE_THRESHOLD: f32 = 0.45;

/// Minimum acceptable WCAG contrast ratio when validating OS-supplied selection text colour.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
const MIN_SELECTION_CONTRAST_RATIO: f32 = 3.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ThemeSelectionColors {
    selection_bg: Color32,
    selection_fg: Color32,
    accent: Color32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PlatformAccentPalette {
    light: ThemeSelectionColors,
    dark: ThemeSelectionColors,
}

impl PlatformAccentPalette {
    /// Derive Light and Dark selection + accent colours from a single OS accent colour
    /// (used on Windows and Linux, where the desktop reports one RGB accent colour).
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    fn from_single_accent(accent: Color32) -> Self {
        let selection_fg = contrasting_selection_fg(accent);
        Self {
            light: ThemeSelectionColors {
                selection_bg: accent,
                selection_fg,
                accent: readable_accent_for_theme(accent, false),
            },
            dark: ThemeSelectionColors {
                selection_bg: accent,
                selection_fg,
                accent: readable_accent_for_theme(accent, true),
            },
        }
    }
}

/// Paint an OS-accent focus outline around a focused `TextEdit`.
///
/// `egui`'s default `TextEdit` focus border reuses `visuals.selection.stroke`, which is
/// high-contrast selection text ink (typically white on solid OS accent bars) and would
/// otherwise blend into white Light-mode text fields.
pub fn paint_text_edit_focus_ring(ui: &Ui, response: &Response) {
    if response.has_focus() {
        ui.painter().rect_stroke(
            response.rect,
            ui.visuals().widgets.active.corner_radius,
            Stroke::new(1.5, ui.visuals().hyperlink_color),
            StrokeKind::Inside,
        );
    }
}

/// Configure `egui` Light and Dark theme styles for crisp, platform-appropriate UI chrome
/// reflecting the operating system's accent / selection colour choice.
pub fn apply_platform_style(ctx: &Context) {
    let accent_palette = resolve_platform_accent_palette();

    ctx.style_mut_of(Theme::Light, |style| {
        apply_common_typography(style);
        apply_platform_visuals(style, false, accent_palette.map(|p| p.light));
    });
    ctx.style_mut_of(Theme::Dark, |style| {
        apply_common_typography(style);
        apply_platform_visuals(style, true, accent_palette.map(|p| p.dark));
    });
}

fn apply_common_typography(style: &mut Style) {
    // Match standard desktop HIG text scale (13pt body/button, 11pt small, 18pt heading).
    style
        .text_styles
        .insert(TextStyle::Body, FontId::new(13.0, FontFamily::Proportional));
    style.text_styles.insert(
        TextStyle::Button,
        FontId::new(13.0, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Small,
        FontId::new(11.0, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Heading,
        FontId::new(18.0, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Monospace,
        FontId::new(12.5, FontFamily::Monospace),
    );
}

fn apply_platform_visuals(
    style: &mut Style,
    dark: bool,
    selection_colors: Option<ThemeSelectionColors>,
) {
    #[cfg(target_os = "macos")]
    {
        let radius = CornerRadius::same(5);
        style.visuals.widgets.noninteractive.corner_radius = radius;
        style.visuals.widgets.inactive.corner_radius = radius;
        style.visuals.widgets.hovered.corner_radius = radius;
        style.visuals.widgets.active.corner_radius = radius;
        style.visuals.widgets.open.corner_radius = radius;
        style.visuals.window_corner_radius = CornerRadius::same(8);
        style.visuals.menu_corner_radius = CornerRadius::same(6);

        if dark {
            style.visuals.window_fill = MACOS_DARK_WINDOW_FILL;
            style.visuals.panel_fill = MACOS_DARK_PANEL_FILL;
        } else {
            style.visuals.window_fill = MACOS_LIGHT_WINDOW_FILL;
            style.visuals.panel_fill = MACOS_LIGHT_PANEL_FILL;
        }
    }

    #[cfg(not(target_os = "macos"))]
    let _ = (dark, CornerRadius::ZERO);

    if let Some(colors) = selection_colors {
        style.visuals.selection.bg_fill = colors.selection_bg;
        style.visuals.selection.stroke = Stroke::new(1.0, colors.selection_fg);
        style.visuals.hyperlink_color = colors.accent;
    }
}

fn resolve_platform_accent_palette() -> Option<PlatformAccentPalette> {
    #[cfg(target_os = "macos")]
    {
        Some(macos_accent::read_macos_palette())
    }

    #[cfg(target_os = "windows")]
    {
        windows_accent::read_windows_accent().map(PlatformAccentPalette::from_single_accent)
    }

    #[cfg(target_os = "linux")]
    {
        linux_accent::read_linux_accent().map(PlatformAccentPalette::from_single_accent)
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        None
    }
}

/// Relative luminance per WCAG 2.1 (0.0 = black, 1.0 = white).
fn relative_luminance(color: Color32) -> f32 {
    fn channel(c: u8) -> f32 {
        let v = f32::from(c) / 255.0;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    }
    0.2126 * channel(color.r()) + 0.7152 * channel(color.g()) + 0.0722 * channel(color.b())
}

/// WCAG 2.1 contrast ratio between two colours (`1.0`..=`21.0`).
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn contrast_ratio(a: Color32, b: Color32) -> f32 {
    let la = relative_luminance(a);
    let lb = relative_luminance(b);
    let (lighter, darker) = if la >= lb { (la, lb) } else { (lb, la) };
    (lighter + 0.05) / (darker + 0.05)
}

/// Pick crisp white or near-black foreground text for a selection bar background.
fn contrasting_selection_fg(bg: Color32) -> Color32 {
    if relative_luminance(bg) > SELECTION_LIGHT_LUMINANCE_THRESHOLD {
        DARK_SELECTION_INK
    } else {
        Color32::WHITE
    }
}

/// Prefer an OS-supplied selection text colour when it has sufficient contrast against `bg`,
/// falling back to `contrasting_selection_fg(bg)` if contrast would be poor.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn ensure_readable_selection_fg(bg: Color32, preferred_fg: Option<Color32>) -> Color32 {
    if let Some(fg) = preferred_fg
        && contrast_ratio(bg, fg) >= MIN_SELECTION_CONTRAST_RATIO
    {
        return fg;
    }
    contrasting_selection_fg(bg)
}

/// Linearly blend two RGB colours (`t = 0.0` -> `a`, `t = 1.0` -> `b`).
#[cfg_attr(target_os = "macos", allow(dead_code))]
fn blend_rgb(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let mix = |ca: u8, cb: u8| -> u8 {
        (f32::from(ca) + (f32::from(cb) - f32::from(ca)) * t)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    Color32::from_rgb(mix(a.r(), b.r()), mix(a.g(), b.g()), mix(a.b(), b.b()))
}

/// Adjust a single OS accent colour so hyperlinks and focused input outlines remain
/// legible against dark or light UI surfaces.
#[cfg_attr(target_os = "macos", allow(dead_code))]
fn readable_accent_for_theme(accent: Color32, dark: bool) -> Color32 {
    let lum = relative_luminance(accent);
    if dark {
        if lum < 0.16 {
            blend_rgb(accent, Color32::WHITE, 0.35)
        } else {
            accent
        }
    } else if lum > 0.40 {
        blend_rgb(accent, DARK_SELECTION_INK, 0.35)
    } else {
        accent
    }
}

/// Decode a Windows `HKCU\Software\Microsoft\Windows\DWM\AccentColor` DWORD (`0xAABBGGRR`).
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
fn decode_windows_abgr(raw: u32) -> Option<Color32> {
    if raw == 0 {
        return None;
    }
    let r = (raw & 0xFF) as u8;
    let g = ((raw >> 8) & 0xFF) as u8;
    let b = ((raw >> 16) & 0xFF) as u8;
    Some(Color32::from_rgb(r, g, b))
}

/// Decode a Windows `HKCU\Software\Microsoft\Windows\DWM\ColorizationColor` DWORD (`0xAARRGGBB`).
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
fn decode_windows_argb(raw: u32) -> Option<Color32> {
    if raw == 0 {
        return None;
    }
    let r = ((raw >> 16) & 0xFF) as u8;
    let g = ((raw >> 8) & 0xFF) as u8;
    let b = (raw & 0xFF) as u8;
    Some(Color32::from_rgb(r, g, b))
}

/// Parse `gdbus` output from `org.freedesktop.portal.Settings` `ReadOne` / `Read`
/// for `org.freedesktop.appearance` / `accent-color` (`(ddd)` in `[0.0, 1.0]`).
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn parse_xdg_accent_color_output(output: &str) -> Option<Color32> {
    let mut floats = Vec::with_capacity(3);
    for token in output.split(|c: char| !matches!(c, '0'..='9' | '.' | '-' | '+' | 'e' | 'E')) {
        if token.is_empty() || token == "-" || token == "+" || token == "." {
            continue;
        }
        if let Ok(v) = token.parse::<f64>() {
            floats.push(v);
            if floats.len() == 3 {
                break;
            }
        }
    }
    if floats.len() != 3 {
        return None;
    }
    // Per the XDG portal spec, any component outside [0.0, 1.0] means "unset / no preference".
    if floats
        .iter()
        .any(|v| !v.is_finite() || *v < 0.0 || *v > 1.0)
    {
        return None;
    }
    let to_u8 = |v: f64| -> u8 { (v * 255.0).round().clamp(0.0, 255.0) as u8 };
    Some(Color32::from_rgb(
        to_u8(floats[0]),
        to_u8(floats[1]),
        to_u8(floats[2]),
    ))
}

/// Map GNOME 47+ `org.gnome.desktop.interface accent-color` string values to Adwaita RGB.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn parse_gnome_accent_name(output: &str) -> Option<Color32> {
    let name = output.trim().trim_matches(|c| c == '\'' || c == '"');
    match name {
        "blue" => Some(Color32::from_rgb(0x35, 0x84, 0xE4)),
        "teal" => Some(Color32::from_rgb(0x21, 0x90, 0xA4)),
        "green" => Some(Color32::from_rgb(0x3A, 0x94, 0x4A)),
        "yellow" => Some(Color32::from_rgb(0xC8, 0x88, 0x00)),
        "orange" => Some(Color32::from_rgb(0xED, 0x5B, 0x00)),
        "red" => Some(Color32::from_rgb(0xE6, 0x2D, 0x42)),
        "pink" => Some(Color32::from_rgb(0xD5, 0x61, 0x99)),
        "purple" => Some(Color32::from_rgb(0x91, 0x41, 0xAC)),
        "slate" => Some(Color32::from_rgb(0x6F, 0x83, 0x96)),
        _ => None,
    }
}

/// Parse an RGB triple (`"R,G,B"`) from KDE's `kdeglobals` INI format.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn parse_kdeglobals_accent(content: &str, allow_selection_fallback: bool) -> Option<Color32> {
    let mut section = "";
    let mut explicit_accent: Option<Color32> = None;
    let mut selection_bg: Option<Color32> = None;

    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            section = &line[1..line.len() - 1];
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let value = value.trim();
        match (section, key) {
            ("General", "AccentColor") => {
                if let Some(c) = parse_rgb_csv(value) {
                    explicit_accent = Some(c);
                }
            }
            ("Colors:Selection", "BackgroundNormal") if allow_selection_fallback => {
                if let Some(c) = parse_rgb_csv(value) {
                    selection_bg = Some(c);
                }
            }
            _ => {}
        }
    }

    explicit_accent.or(selection_bg)
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn parse_rgb_csv(s: &str) -> Option<Color32> {
    let mut parts = s.split(',').map(|p| p.trim().parse::<u8>().ok());
    let r = parts.next()??;
    let g = parts.next()??;
    let b = parts.next()??;
    if parts.next().is_some() {
        return None;
    }
    Some(Color32::from_rgb(r, g, b))
}

#[cfg(target_os = "macos")]
mod macos_accent {
    use std::cell::Cell;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Mutex, Once};

    use block2::StackBlock;
    use egui::{Color32, Context};
    use objc2::rc::Retained;
    use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
    use objc2_app_kit::{
        NSAppearance, NSAppearanceName, NSAppearanceNameAqua, NSAppearanceNameDarkAqua, NSColor,
        NSColorSpace, NSSystemColorsDidChangeNotification,
    };
    use objc2_foundation::{NSNotification, NSNotificationCenter, NSObject};

    use super::{
        MACOS_DARK_ACCENT_FALLBACK, MACOS_DARK_SELECTION_BG_FALLBACK, MACOS_LIGHT_ACCENT_FALLBACK,
        MACOS_LIGHT_SELECTION_BG_FALLBACK, PlatformAccentPalette, ThemeSelectionColors,
        ensure_readable_selection_fg,
    };

    static OBSERVER_REGISTERED: Once = Once::new();
    static SYSTEM_COLORS_CHANGED: AtomicBool = AtomicBool::new(false);
    static REPAINT_CTX: Mutex<Option<Context>> = Mutex::new(None);

    define_class!(
        // SAFETY:
        // - `NSObject` has no subclassing restrictions.
        // - `GuidesSystemColorsObserver` holds no ivars and implements no `Drop`.
        #[unsafe(super(NSObject))]
        #[thread_kind = MainThreadOnly]
        #[name = "GuidesSystemColorsObserver"]
        struct GuidesSystemColorsObserver;

        impl GuidesSystemColorsObserver {
            #[unsafe(method(handleSystemColorsDidChange:))]
            fn handle_system_colors_did_change(&self, _notification: &NSNotification) {
                SYSTEM_COLORS_CHANGED.store(true, Ordering::Release);
                let ctx = REPAINT_CTX
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .clone();
                if let Some(ctx) = ctx {
                    ctx.request_repaint();
                }
            }
        }
    );

    impl GuidesSystemColorsObserver {
        fn new(mtm: MainThreadMarker) -> Retained<Self> {
            let this = mtm.alloc::<Self>().set_ivars(());
            // SAFETY: `NSObject`'s `init` is safe on a freshly allocated subclass instance.
            unsafe { msg_send![super(this), init] }
        }
    }

    /// Observe `NSSystemColorsDidChangeNotification` so changing macOS's Accent colour in
    /// System Settings updates menus, dropdowns, and controls immediately without restarting.
    pub fn install_system_colors_observer(ctx: &Context) {
        {
            let mut slot = REPAINT_CTX
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            *slot = Some(ctx.clone());
        }

        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };

        OBSERVER_REGISTERED.call_once(|| {
            let observer = GuidesSystemColorsObserver::new(mtm);
            let center = NSNotificationCenter::defaultCenter();
            // SAFETY:
            // - `observer` implements `handleSystemColorsDidChange:` matching the selector.
            // - `observer` is intentionally leaked via `std::mem::forget` so it stays valid
            //   for the lifetime of the process while registered with `NSNotificationCenter`.
            unsafe {
                center.addObserver_selector_name_object(
                    observer.as_ref(),
                    sel!(handleSystemColorsDidChange:),
                    Some(NSSystemColorsDidChangeNotification),
                    None,
                );
            }
            std::mem::forget(observer);
        });
    }

    /// Returns `true` once if macOS reported a system colour change since the last check.
    pub fn take_system_colors_changed() -> bool {
        SYSTEM_COLORS_CHANGED.swap(false, Ordering::AcqRel)
    }

    pub fn read_macos_palette() -> PlatformAccentPalette {
        // SAFETY: `NSAppearanceNameAqua` and `NSAppearanceNameDarkAqua` are immutable
        // AppKit global string constants.
        let light = unsafe {
            read_for_appearance(
                NSAppearanceNameAqua,
                MACOS_LIGHT_SELECTION_BG_FALLBACK,
                MACOS_LIGHT_ACCENT_FALLBACK,
            )
        };
        let dark = unsafe {
            read_for_appearance(
                NSAppearanceNameDarkAqua,
                MACOS_DARK_SELECTION_BG_FALLBACK,
                MACOS_DARK_ACCENT_FALLBACK,
            )
        };
        PlatformAccentPalette { light, dark }
    }

    #[derive(Clone, Copy, Default)]
    struct RawMacosColors {
        selected_bg: Option<Color32>,
        selected_fg: Option<Color32>,
        accent: Option<Color32>,
    }

    fn read_for_appearance(
        appearance_name: &NSAppearanceName,
        fallback_bg: Color32,
        fallback_accent: Color32,
    ) -> ThemeSelectionColors {
        let resolved = Cell::new(RawMacosColors::default());

        let query = || {
            let selected_bg = nscolor_to_srgb(&NSColor::selectedContentBackgroundColor());
            let accent = nscolor_to_srgb(&NSColor::controlAccentColor());
            let selected_fg = nscolor_to_srgb(&NSColor::selectedMenuItemTextColor())
                .or_else(|| nscolor_to_srgb(&NSColor::alternateSelectedControlTextColor()));
            resolved.set(RawMacosColors {
                selected_bg,
                selected_fg,
                accent,
            });
        };

        if let Some(appearance) = NSAppearance::appearanceNamed(appearance_name) {
            let block = StackBlock::new(query);
            appearance.performAsCurrentDrawingAppearance(&block);
        } else {
            query();
        }

        let raw = resolved.get();
        let accent = raw.accent.unwrap_or(fallback_accent);
        let selection_bg = raw.selected_bg.unwrap_or(fallback_bg);
        let selection_fg = ensure_readable_selection_fg(selection_bg, raw.selected_fg);

        ThemeSelectionColors {
            selection_bg,
            selection_fg,
            accent,
        }
    }

    fn nscolor_to_srgb(color: &NSColor) -> Option<Color32> {
        let srgb_space = NSColorSpace::sRGBColorSpace();
        let converted = color.colorUsingColorSpace(&srgb_space)?;
        let to_u8 = |c: f64| -> u8 { (c * 255.0).round().clamp(0.0, 255.0) as u8 };
        Some(Color32::from_rgb(
            to_u8(converted.redComponent()),
            to_u8(converted.greenComponent()),
            to_u8(converted.blueComponent()),
        ))
    }
}

#[cfg(target_os = "macos")]
pub use macos_accent::{install_system_colors_observer, take_system_colors_changed};

#[cfg(target_os = "windows")]
mod windows_accent {
    use std::ffi::c_void;

    use egui::Color32;

    use super::{decode_windows_abgr, decode_windows_argb};

    // Win32 predefined HKEY_CURRENT_USER: ((HKEY)(ULONG_PTR)((LONG)0x80000001))
    // Sign-extended from i32 (-0x7FFF_FFFF): 0xFFFF_FFFF_8000_0001 on 64-bit, 0x8000_0001 on 32-bit.
    const HKEY_CURRENT_USER: *mut c_void = (-0x7FFF_FFFF_isize) as *mut c_void;
    const RRF_RT_REG_DWORD: u32 = 0x0000_0010;
    const ERROR_SUCCESS: i32 = 0;

    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn RegGetValueW(
            hkey: *mut c_void,
            lp_sub_key: *const u16,
            lp_value: *const u16,
            dw_flags: u32,
            pdw_type: *mut u32,
            pv_data: *mut c_void,
            pcb_data: *mut u32,
        ) -> i32;
    }

    pub fn read_windows_accent() -> Option<Color32> {
        read_dwm_dword("AccentColor")
            .and_then(decode_windows_abgr)
            .or_else(|| read_dwm_dword("ColorizationColor").and_then(decode_windows_argb))
    }

    fn read_dwm_dword(value_name: &str) -> Option<u32> {
        let subkey: Vec<u16> = "Software\\Microsoft\\Windows\\DWM\0"
            .encode_utf16()
            .collect();
        let value: Vec<u16> = value_name
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();

        let mut data: u32 = 0;
        let mut data_size: u32 = std::mem::size_of::<u32>() as u32;

        // SAFETY: `subkey` and `value` are NUL-terminated UTF-16 buffers, `data` is a
        // 4-byte aligned `u32` buffer matching `data_size`, and `RRF_RT_REG_DWORD`
        // restricts the registry read to a 4-byte DWORD.
        let status = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                subkey.as_ptr(),
                value.as_ptr(),
                RRF_RT_REG_DWORD,
                std::ptr::null_mut(),
                std::ptr::from_mut(&mut data).cast::<c_void>(),
                &mut data_size,
            )
        };

        (status == ERROR_SUCCESS && data_size == std::mem::size_of::<u32>() as u32).then_some(data)
    }
}

#[cfg(target_os = "linux")]
mod linux_accent {
    use std::path::PathBuf;
    use std::process::{Command, Stdio};

    use egui::Color32;

    use super::{parse_gnome_accent_name, parse_kdeglobals_accent, parse_xdg_accent_color_output};

    pub fn read_linux_accent() -> Option<Color32> {
        if let Some(color) = read_xdg_portal_accent() {
            return Some(color);
        }

        let is_kde = std::env::var("XDG_CURRENT_DESKTOP")
            .ok()
            .is_some_and(|v| v.to_ascii_lowercase().contains("kde"));

        if is_kde && let Some(color) = read_kdeglobals_accent(true) {
            return Some(color);
        }

        if let Some(color) = read_gsettings_accent() {
            return Some(color);
        }

        read_kdeglobals_accent(false)
    }

    fn read_xdg_portal_accent() -> Option<Color32> {
        // Avoid spawning gdbus when no D-Bus session bus is active (e.g. headless CI).
        if std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_none_or(|v| v.is_empty()) {
            return None;
        }

        for method in [
            "org.freedesktop.portal.Settings.ReadOne",
            "org.freedesktop.portal.Settings.Read",
        ] {
            let output = Command::new("gdbus")
                .args([
                    "call",
                    "--session",
                    "--timeout",
                    "1",
                    "--dest",
                    "org.freedesktop.portal.Desktop",
                    "--object-path",
                    "/org/freedesktop/portal/desktop",
                    "--method",
                    method,
                    "org.freedesktop.appearance",
                    "accent-color",
                ])
                .stdin(Stdio::null())
                .stderr(Stdio::null())
                .output()
                .ok()?;

            if output.status.success() {
                let stdout = String::from_utf8_lossy(&output.stdout);
                if let Some(color) = parse_xdg_accent_color_output(&stdout) {
                    return Some(color);
                }
            }
        }
        None
    }

    fn read_gsettings_accent() -> Option<Color32> {
        let output = Command::new("gsettings")
            .args(["get", "org.gnome.desktop.interface", "accent-color"])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .ok()?;

        if !output.status.success() {
            return None;
        }
        let stdout = String::from_utf8_lossy(&output.stdout);
        parse_gnome_accent_name(&stdout)
    }

    fn read_kdeglobals_accent(allow_selection_fallback: bool) -> Option<Color32> {
        let path = kdeglobals_path()?;
        let content = std::fs::read_to_string(path).ok()?;
        parse_kdeglobals_accent(&content, allow_selection_fallback)
    }

    fn kdeglobals_path() -> Option<PathBuf> {
        if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) {
            return Some(PathBuf::from(xdg).join("kdeglobals"));
        }
        let home = std::env::var_os("HOME").filter(|v| !v.is_empty())?;
        Some(PathBuf::from(home).join(".config").join("kdeglobals"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contrasting_selection_fg_picks_white_on_dark_and_dark_ink_on_bright() {
        // Classic macOS/Windows/GNOME blues, purples, reds, greens -> white text
        assert_eq!(
            contrasting_selection_fg(Color32::from_rgb(0x00, 0x58, 0xD0)),
            Color32::WHITE
        );
        assert_eq!(
            contrasting_selection_fg(Color32::from_rgb(0x35, 0x84, 0xE4)),
            Color32::WHITE
        );
        assert_eq!(
            contrasting_selection_fg(Color32::from_rgb(0x91, 0x41, 0xAC)),
            Color32::WHITE
        );

        // Bright yellow / pastel lime -> dark ink
        assert_eq!(
            contrasting_selection_fg(Color32::from_rgb(0xFF, 0xD6, 0x0A)),
            DARK_SELECTION_INK
        );
        assert_eq!(
            contrasting_selection_fg(Color32::from_rgb(0xD8, 0xF5, 0xA2)),
            DARK_SELECTION_INK
        );
    }

    #[test]
    fn ensure_readable_selection_fg_rejects_low_contrast_blue_on_blue() {
        let dark_blue = Color32::from_rgb(0x14, 0x4E, 0x8C);
        let bright_blue = Color32::from_rgb(0x0A, 0x84, 0xFF);
        assert!(contrast_ratio(dark_blue, bright_blue) < MIN_SELECTION_CONTRAST_RATIO);
        assert_eq!(
            ensure_readable_selection_fg(dark_blue, Some(bright_blue)),
            Color32::WHITE
        );
        assert_eq!(
            ensure_readable_selection_fg(dark_blue, Some(Color32::WHITE)),
            Color32::WHITE
        );
    }

    #[test]
    fn windows_dwm_color_decoders_handle_abgr_and_argb() {
        // Default Windows blue #0078D7: AccentColor is ABGR 0xFFD77800
        assert_eq!(
            decode_windows_abgr(0xFF_D7_78_00),
            Some(Color32::from_rgb(0x00, 0x78, 0xD7))
        );
        // ColorizationColor is ARGB 0xC40078D7
        assert_eq!(
            decode_windows_argb(0xC4_00_78_D7),
            Some(Color32::from_rgb(0x00, 0x78, 0xD7))
        );
        assert_eq!(decode_windows_abgr(0), None);
        assert_eq!(decode_windows_argb(0), None);
    }

    #[test]
    fn parses_xdg_portal_accent_color_outputs() {
        // ReadOne format
        assert_eq!(
            parse_xdg_accent_color_output(
                "(<(0.20784313725490197, 0.5176470588235295, 0.8941176470588236)>,)\n"
            ),
            Some(Color32::from_rgb(0x35, 0x84, 0xE4))
        );
        // Read (double-wrapped variant) + explicit `double` annotation
        assert_eq!(
            parse_xdg_accent_color_output("(<<(double 0.5, 0.0, 1.0)>>,)"),
            Some(Color32::from_rgb(128, 0, 255))
        );
        // Unset / out-of-range sentinel per XDG spec
        assert_eq!(
            parse_xdg_accent_color_output("(<(-1.0, -1.0, -1.0)>,)"),
            None
        );
        assert_eq!(parse_xdg_accent_color_output("(<(1.5, 0.2, 0.2)>,)"), None);
    }

    #[test]
    fn parses_gnome_accent_names_and_kdeglobals() {
        assert_eq!(
            parse_gnome_accent_name("'purple'\n"),
            Some(Color32::from_rgb(0x91, 0x41, 0xAC))
        );
        assert_eq!(parse_gnome_accent_name("'unknown'"), None);

        let kde_explicit = "\
[General]
AccentColor=145,65,172

[Colors:Selection]
BackgroundNormal=61,174,233
";
        assert_eq!(
            parse_kdeglobals_accent(kde_explicit, true),
            Some(Color32::from_rgb(145, 65, 172))
        );

        let kde_selection_only = "\
[Colors:Selection]
BackgroundNormal=61,174,233
";
        assert_eq!(
            parse_kdeglobals_accent(kde_selection_only, true),
            Some(Color32::from_rgb(61, 174, 233))
        );
        assert_eq!(parse_kdeglobals_accent(kde_selection_only, false), None);
    }

    #[test]
    fn from_single_accent_keeps_selection_and_accent_legible_in_both_themes() {
        // Very dark accent (e.g. deep navy): dark-mode accent should lighten for visibility.
        let deep_navy = Color32::from_rgb(0x10, 0x20, 0x55);
        let navy_palette = PlatformAccentPalette::from_single_accent(deep_navy);
        assert_eq!(navy_palette.dark.selection_bg, deep_navy);
        assert_eq!(navy_palette.dark.selection_fg, Color32::WHITE);
        assert!(relative_luminance(navy_palette.dark.accent) > relative_luminance(deep_navy));

        // Very bright accent (e.g. yellow): dark ink on selection bar, darkened light-mode accent.
        let bright_yellow = Color32::from_rgb(0xFF, 0xD6, 0x0A);
        let yellow_palette = PlatformAccentPalette::from_single_accent(bright_yellow);
        assert_eq!(yellow_palette.light.selection_fg, DARK_SELECTION_INK);
        assert_eq!(yellow_palette.dark.selection_fg, DARK_SELECTION_INK);
        assert!(
            relative_luminance(yellow_palette.light.accent) < relative_luminance(bright_yellow)
        );
    }

    #[test]
    fn apply_platform_style_sets_high_contrast_selection_for_both_themes() {
        let ctx = Context::default();
        apply_platform_style(&ctx);

        for theme in [Theme::Light, Theme::Dark] {
            let style = ctx.style_of(theme);
            let bg = style.visuals.selection.bg_fill;
            let fg = style.visuals.selection.stroke.color;
            let ratio = contrast_ratio(bg, fg);
            assert!(
                ratio >= MIN_SELECTION_CONTRAST_RATIO,
                "selection contrast too low in {theme:?}: bg={bg:?}, fg={fg:?}, ratio={ratio:.2}"
            );
        }
    }
}
