//! Platform-native UI chrome styling (typography scale, corner radii, and macOS
//! accent colours) applied cleanly to both Light and Dark themes without touching
//! Norton Guide entry rendering.

use egui::{Color32, Context, CornerRadius, FontFamily, FontId, Style, TextStyle, Theme};

// macOS Human Interface Guidelines palette constants
#[cfg(target_os = "macos")]
const MACOS_DARK_ACCENT: Color32 = Color32::from_rgb(0x0A, 0x84, 0xFF);
#[cfg(target_os = "macos")]
const MACOS_DARK_SELECTION_BG: Color32 = Color32::from_rgb(0x14, 0x4E, 0x8C);
#[cfg(target_os = "macos")]
const MACOS_DARK_WINDOW_FILL: Color32 = Color32::from_rgb(0x1E, 0x1E, 0x1E);
#[cfg(target_os = "macos")]
const MACOS_DARK_PANEL_FILL: Color32 = Color32::from_rgb(0x25, 0x25, 0x26);

#[cfg(target_os = "macos")]
const MACOS_LIGHT_ACCENT: Color32 = Color32::from_rgb(0x00, 0x7A, 0xFF);
#[cfg(target_os = "macos")]
const MACOS_LIGHT_SELECTION_BG: Color32 = Color32::from_rgb(0xC7, 0xDF, 0xFC);
#[cfg(target_os = "macos")]
const MACOS_LIGHT_WINDOW_FILL: Color32 = Color32::from_rgb(0xF6, 0xF6, 0xF7);
#[cfg(target_os = "macos")]
const MACOS_LIGHT_PANEL_FILL: Color32 = Color32::from_rgb(0xF2, 0xF2, 0xF4);

/// Configure `egui` Light and Dark theme styles for crisp, platform-appropriate UI chrome.
pub fn apply_platform_style(ctx: &Context) {
    ctx.style_mut_of(Theme::Light, |style| {
        apply_common_typography(style);
        apply_platform_visuals(style, false);
    });
    ctx.style_mut_of(Theme::Dark, |style| {
        apply_common_typography(style);
        apply_platform_visuals(style, true);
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

fn apply_platform_visuals(style: &mut Style, dark: bool) {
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
            style.visuals.selection.bg_fill = MACOS_DARK_SELECTION_BG;
            style.visuals.selection.stroke.color = MACOS_DARK_ACCENT;
            style.visuals.hyperlink_color = MACOS_DARK_ACCENT;
            style.visuals.window_fill = MACOS_DARK_WINDOW_FILL;
            style.visuals.panel_fill = MACOS_DARK_PANEL_FILL;
        } else {
            style.visuals.selection.bg_fill = MACOS_LIGHT_SELECTION_BG;
            style.visuals.selection.stroke.color = MACOS_LIGHT_ACCENT;
            style.visuals.hyperlink_color = MACOS_LIGHT_ACCENT;
            style.visuals.window_fill = MACOS_LIGHT_WINDOW_FILL;
            style.visuals.panel_fill = MACOS_LIGHT_PANEL_FILL;
        }
    }

    #[cfg(not(target_os = "macos"))]
    {
        let _ = (style, dark, Color32::TRANSPARENT, CornerRadius::ZERO);
    }
}
