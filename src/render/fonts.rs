//! Bundled CP437-capable monospace font (`DejaVu Sans Mono`), native platform
//! UI font loading (San Francisco on macOS, Segoe UI on Windows, desktop sans-serif
//! on Linux), and system monospace font discovery via `fontdb`.

use std::collections::BTreeSet;
use std::sync::Arc;

use egui::epaint::text::{FontTweak, VariationCoords};
use egui::{FontData, FontDefinitions, FontFamily};

/// Custom `egui::FontFamily::Name` used for regular Norton Guide content.
pub const GUIDE_FONT_FAMILY: &str = "guide_mono";
/// Custom `egui::FontFamily::Name` used for bold (`^b`) Norton Guide content.
pub const GUIDE_BOLD_FONT_FAMILY: &str = "guide_mono_bold";

/// Display name for the bundled CP437-capable default guide font.
pub const BUNDLED_FONT_NAME: &str = "DejaVu Sans Mono (Bundled)";

const BUNDLED_REGULAR_TTF: &[u8] = include_bytes!("../../assets/fonts/DejaVuSansMono.ttf");
const BUNDLED_BOLD_TTF: &[u8] = include_bytes!("../../assets/fonts/DejaVuSansMono-Bold.ttf");

/// Cached native UI font bytes + display name.
struct SystemUiFont {
    display_name: String,
    bytes: Arc<[u8]>,
}

/// Discovered system monospace font catalog + cached platform UI font powered by `fontdb`.
pub struct FontCatalog {
    db: fontdb::Database,
    monospace_families: Vec<String>,
    system_ui_font: Option<SystemUiFont>,
}

impl FontCatalog {
    /// Load system fonts, index available monospace families, and cache the native UI font.
    pub fn load_system() -> Self {
        let mut db = fontdb::Database::new();
        db.load_system_fonts();

        let mut families = BTreeSet::new();
        for face in db.faces() {
            if face.monospaced
                && let Some((name, _)) = face.families.first()
            {
                families.insert(name.clone());
            }
        }

        let mut monospace_families = Vec::with_capacity(families.len() + 1);
        monospace_families.push(BUNDLED_FONT_NAME.to_string());
        monospace_families.extend(families);

        let system_ui_font = discover_system_ui_font(&db);

        Self {
            db,
            monospace_families,
            system_ui_font,
        }
    }

    /// List of selectable guide monospace font names (bundled default first, then sorted system fonts).
    pub fn families(&self) -> &[String] {
        &self.monospace_families
    }

    /// Human-readable name of the detected platform UI font, if found.
    pub fn system_ui_font_name(&self) -> Option<&str> {
        self.system_ui_font
            .as_ref()
            .map(|f| f.display_name.as_str())
    }

    /// Attempt to load raw TTF/OTF bytes for a system font family (regular and optional bold).
    fn load_system_family_bytes(&self, family: &str) -> Option<(Vec<u8>, Option<Vec<u8>>)> {
        let regular_query = fontdb::Query {
            families: &[fontdb::Family::Name(family)],
            weight: fontdb::Weight::NORMAL,
            stretch: fontdb::Stretch::Normal,
            style: fontdb::Style::Normal,
        };
        let regular_id = self.db.query(&regular_query)?;
        let regular_bytes = read_face_bytes(&self.db, regular_id)?;

        let bold_query = fontdb::Query {
            families: &[fontdb::Family::Name(family)],
            weight: fontdb::Weight::BOLD,
            stretch: fontdb::Stretch::Normal,
            style: fontdb::Style::Normal,
        };
        let bold_bytes = self
            .db
            .query(&bold_query)
            .filter(|&id| id != regular_id)
            .and_then(|id| read_face_bytes(&self.db, id));

        Some((regular_bytes, bold_bytes))
    }
}

fn read_face_bytes(db: &fontdb::Database, id: fontdb::ID) -> Option<Vec<u8>> {
    let face = db.face(id)?;
    match &face.source {
        fontdb::Source::Binary(data) => Some(data.as_ref().as_ref().to_vec()),
        fontdb::Source::File(path) => std::fs::read(path).ok(),
        fontdb::Source::SharedFile(_, data) => Some(data.as_ref().as_ref().to_vec()),
    }
}

fn query_ui_face(db: &fontdb::Database, family: fontdb::Family<'_>) -> Option<SystemUiFont> {
    let query = fontdb::Query {
        families: &[family],
        weight: fontdb::Weight::NORMAL,
        stretch: fontdb::Stretch::Normal,
        style: fontdb::Style::Normal,
    };
    let id = db.query(&query)?;
    let display_name = db
        .face(id)
        .and_then(|f| f.families.first())
        .map(|(name, _)| name.clone())
        .unwrap_or_else(|| "System Sans".to_string());
    let bytes = read_face_bytes(db, id)?;
    Some(SystemUiFont {
        display_name,
        bytes: bytes.into(),
    })
}

fn discover_system_ui_font(db: &fontdb::Database) -> Option<SystemUiFont> {
    #[cfg(target_os = "macos")]
    {
        // Apple's native system UI font (San Francisco)
        if let Ok(bytes) = std::fs::read("/System/Library/Fonts/SFNS.ttf") {
            return Some(SystemUiFont {
                display_name: "San Francisco".to_string(),
                bytes: bytes.into(),
            });
        }
        for name in ["Helvetica Neue", "Helvetica"] {
            if let Some(font) = query_ui_face(db, fontdb::Family::Name(name)) {
                return Some(font);
            }
        }
        query_ui_face(db, fontdb::Family::SansSerif)
    }

    #[cfg(target_os = "windows")]
    {
        if let Some(font) = query_ui_face(db, fontdb::Family::Name("Segoe UI")) {
            return Some(font);
        }
        query_ui_face(db, fontdb::Family::SansSerif)
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        for name in [
            "Adwaita Sans",
            "Cantarell",
            "Inter",
            "Noto Sans",
            "Ubuntu",
            "DejaVu Sans",
        ] {
            if let Some(font) = query_ui_face(db, fontdb::Family::Name(name)) {
                return Some(font);
            }
        }
        query_ui_face(db, fontdb::Family::SansSerif)
    }
}

/// Configure `egui` font definitions:
/// - `FontFamily::Proportional` uses the cached native platform UI font (when enabled),
///   followed by our bundled `DejaVu Sans Mono` so CP437/DOS UTF-8 glyphs from guides
///   render crisply in titles, menus, See Also lists, and bookmarks.
/// - `GUIDE_FONT_FAMILY` and `GUIDE_BOLD_FONT_FAMILY` use the user's selected monospace
///   font with bundled `DejaVu Sans Mono` as CP437 fallback.
pub fn apply_guide_font(
    ctx: &egui::Context,
    catalog: &FontCatalog,
    selected_family: &str,
    use_system_ui_font: bool,
) {
    let mut fonts = FontDefinitions::default();

    fonts.font_data.insert(
        "bundled_dejavu_mono".to_owned(),
        Arc::new(FontData::from_static(BUNDLED_REGULAR_TTF)),
    );
    fonts.font_data.insert(
        "bundled_dejavu_mono_bold".to_owned(),
        Arc::new(FontData::from_static(BUNDLED_BOLD_TTF)),
    );

    // 1. Configure Proportional UI font chain (native OS UI font -> CP437 fallback -> egui defaults)
    let default_prop = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();

    let mut prop_chain = Vec::with_capacity(default_prop.len() + 2);
    if use_system_ui_font && let Some(sys_font) = &catalog.system_ui_font {
        let mut data = FontData::from_owned(sys_font.bytes.to_vec());
        // If this is a variable font with a `wght` axis (e.g. macOS SFNS.ttf),
        // pin regular UI weight (400) explicitly so it renders at crisp native weight.
        let has_wght = data
            .variation_axes()
            .iter()
            .any(|axis| axis.tag.as_ref() == b"wght");
        if has_wght {
            data = data.tweak(FontTweak {
                coords: VariationCoords::new([(b"wght", 400.0)]),
                ..Default::default()
            });
        }
        fonts
            .font_data
            .insert("system_ui_font".to_owned(), Arc::new(data));
        prop_chain.push("system_ui_font".to_owned());
        // Place bundled DejaVu Sans Mono directly behind the OS UI font so CP437
        // box-drawing & DOS symbols decoded to UTF-8 by `norton-guide` render cleanly.
        prop_chain.push("bundled_dejavu_mono".to_owned());
        prop_chain.extend(default_prop);
    } else {
        prop_chain.extend(default_prop);
        prop_chain.push("bundled_dejavu_mono".to_owned());
    }
    fonts.families.insert(FontFamily::Proportional, prop_chain);

    // 2. Configure Guide entry monospace font families
    let mut regular_chain = Vec::new();
    let mut bold_chain = Vec::new();

    if selected_family != BUNDLED_FONT_NAME
        && let Some((regular_bytes, bold_bytes)) = catalog.load_system_family_bytes(selected_family)
    {
        fonts.font_data.insert(
            "selected_user_mono".to_owned(),
            Arc::new(FontData::from_owned(regular_bytes)),
        );
        regular_chain.push("selected_user_mono".to_owned());

        if let Some(bold) = bold_bytes {
            fonts.font_data.insert(
                "selected_user_mono_bold".to_owned(),
                Arc::new(FontData::from_owned(bold)),
            );
            bold_chain.push("selected_user_mono_bold".to_owned());
        } else {
            bold_chain.push("selected_user_mono".to_owned());
        }
    }

    // Always append bundled DejaVu Sans Mono as fallback for CP437 / box-drawing glyphs.
    regular_chain.push("bundled_dejavu_mono".to_owned());
    bold_chain.push("bundled_dejavu_mono_bold".to_owned());
    bold_chain.push("bundled_dejavu_mono".to_owned());

    // Also include egui's default monospace as final fallback.
    if let Some(defaults) = fonts.families.get(&FontFamily::Monospace).cloned() {
        for name in defaults {
            if !regular_chain.contains(&name) {
                regular_chain.push(name.clone());
            }
            if !bold_chain.contains(&name) {
                bold_chain.push(name);
            }
        }
    }

    fonts
        .families
        .insert(FontFamily::Name(GUIDE_FONT_FAMILY.into()), regular_chain);
    fonts
        .families
        .insert(FontFamily::Name(GUIDE_BOLD_FONT_FAMILY.into()), bold_chain);

    ctx.set_fonts(fonts);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_system_ui_font_and_monospace_catalog() {
        let catalog = FontCatalog::load_system();
        assert!(!catalog.families().is_empty());
        assert_eq!(catalog.families()[0], BUNDLED_FONT_NAME);

        #[cfg(target_os = "macos")]
        {
            let name = catalog
                .system_ui_font_name()
                .expect("expected a macOS system UI font");
            assert!(!name.is_empty());
        }
    }
}
