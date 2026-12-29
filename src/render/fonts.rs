//! Bundled CP437-capable monospace font (`DejaVu Sans Mono`) plus system
//! monospace font discovery via `fontdb`.

use std::collections::BTreeSet;
use std::sync::Arc;

use egui::{FontData, FontDefinitions, FontFamily};

/// Custom `egui::FontFamily::Name` used for regular Norton Guide content.
pub const GUIDE_FONT_FAMILY: &str = "guide_mono";
/// Custom `egui::FontFamily::Name` used for bold (`^b`) Norton Guide content.
pub const GUIDE_BOLD_FONT_FAMILY: &str = "guide_mono_bold";

/// Display name for the bundled CP437-capable default font.
pub const BUNDLED_FONT_NAME: &str = "DejaVu Sans Mono (Bundled)";

const BUNDLED_REGULAR_TTF: &[u8] = include_bytes!("../../assets/fonts/DejaVuSansMono.ttf");
const BUNDLED_BOLD_TTF: &[u8] = include_bytes!("../../assets/fonts/DejaVuSansMono-Bold.ttf");

/// Discovered system monospace font catalog powered by `fontdb`.
pub struct FontCatalog {
    db: fontdb::Database,
    monospace_families: Vec<String>,
}

impl FontCatalog {
    /// Load system fonts and index all available monospace font families.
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

        Self {
            db,
            monospace_families,
        }
    }

    /// List of selectable font names (bundled default first, then sorted system monospace fonts).
    pub fn families(&self) -> &[String] {
        &self.monospace_families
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
        let regular_bytes = self.read_face_bytes(regular_id)?;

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
            .and_then(|id| self.read_face_bytes(id));

        Some((regular_bytes, bold_bytes))
    }

    fn read_face_bytes(&self, id: fontdb::ID) -> Option<Vec<u8>> {
        let face = self.db.face(id)?;
        match &face.source {
            fontdb::Source::Binary(data) => Some(data.as_ref().as_ref().to_vec()),
            fontdb::Source::File(path) => std::fs::read(path).ok(),
            fontdb::Source::SharedFile(_, data) => Some(data.as_ref().as_ref().to_vec()),
        }
    }
}

/// Configure `egui` font definitions so `GUIDE_FONT_FAMILY` and `GUIDE_BOLD_FONT_FAMILY`
/// use the selected font, always falling back to the bundled `DejaVu Sans Mono`
/// so CP437 box-drawing and DOS symbols never show missing-glyph boxes.
pub fn apply_guide_font(ctx: &egui::Context, catalog: &FontCatalog, selected_family: &str) {
    let mut fonts = FontDefinitions::default();

    fonts.font_data.insert(
        "bundled_dejavu_mono".to_owned(),
        Arc::new(FontData::from_static(BUNDLED_REGULAR_TTF)),
    );
    fonts.font_data.insert(
        "bundled_dejavu_mono_bold".to_owned(),
        Arc::new(FontData::from_static(BUNDLED_BOLD_TTF)),
    );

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

    // Also append bundled DejaVu Sans Mono as a fallback for Proportional UI text
    // so CP437 / Unicode symbols in guide titles, bookmarks, and buttons never show missing boxes.
    if let Some(prop) = fonts.families.get_mut(&FontFamily::Proportional) {
        prop.push("bundled_dejavu_mono".to_owned());
    }

    fonts
        .families
        .insert(FontFamily::Name(GUIDE_FONT_FAMILY.into()), regular_chain);
    fonts
        .families
        .insert(FontFamily::Name(GUIDE_BOLD_FONT_FAMILY.into()), bold_chain);

    ctx.set_fonts(fonts);
}
