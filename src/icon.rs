//! Application identity and embedded icon helpers for runtime windows and in-app UI.

use egui::{ColorImage, Context, IconData, TextureHandle, TextureOptions};

/// Reverse-DNS application ID used for Wayland `app_id`, Freedesktop `.desktop`
/// matching (`org.davep.guides.desktop`), and macOS `CFBundleIdentifier`.
pub const APP_ID: &str = "org.davep.guides";

/// Embedded 256×256 RGBA PNG used for the runtime window/Dock icon and About dialog.
const APP_ICON_PNG: &[u8] = include_bytes!("../assets/icons/icon-256.png");

/// Decode the embedded application icon into `egui::IconData`.
pub fn load_app_icon() -> IconData {
    eframe::icon_data::from_png_bytes(APP_ICON_PNG)
        .expect("embedded assets/icons/icon-256.png must be a valid PNG")
}

/// Return the `IconData` to pass to `ViewportBuilder::with_icon`.
///
/// On macOS, when launched from a `.app` bundle that already supplies `Guides.icns`,
/// we return `IconData::default()` so `eframe` leaves macOS's multi-resolution bundle
/// icon intact instead of replacing it at runtime. In all other cases (including
/// `cargo run` on macOS, Windows, and Linux X11), we supply the embedded PNG icon.
pub fn viewport_icon() -> IconData {
    #[cfg(target_os = "macos")]
    if running_from_app_bundle_with_icns() {
        return IconData::default();
    }

    load_app_icon()
}

/// Upload the embedded application icon as an `egui` texture for in-app display (e.g. About dialog).
pub fn load_app_icon_texture(ctx: &Context) -> TextureHandle {
    let icon = load_app_icon();
    let image = ColorImage::from_rgba_unmultiplied(
        [icon.width as usize, icon.height as usize],
        &icon.rgba,
    );
    ctx.load_texture("guides_app_icon", image, TextureOptions::LINEAR)
}

#[cfg(target_os = "macos")]
fn running_from_app_bundle_with_icns() -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let Some(macos_dir) = exe.parent() else {
        return false;
    };
    let Some(contents_dir) = macos_dir.parent() else {
        return false;
    };
    let Some(bundle_dir) = contents_dir.parent() else {
        return false;
    };
    let is_bundle = macos_dir.file_name().is_some_and(|n| n == "MacOS")
        && contents_dir.file_name().is_some_and(|n| n == "Contents")
        && bundle_dir.extension().is_some_and(|ext| ext == "app");
    is_bundle && contents_dir.join("Resources").join("Guides.icns").is_file()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_icon_decodes_as_256px_transparent_rgba() {
        let icon = load_app_icon();
        assert_eq!(icon.width, 256);
        assert_eq!(icon.height, 256);
        assert_eq!(icon.rgba.len(), 256 * 256 * 4);

        // Top-left corner should be transparent (outside the squircle).
        assert_eq!(icon.rgba[3], 0, "top-left corner should be transparent");

        // Center pixel should be opaque.
        let center_idx = (128 * 256 + 128) * 4;
        assert_eq!(icon.rgba[center_idx + 3], 255, "center should be opaque");
    }
}
