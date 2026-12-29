//! Standard 16-colour CGA/EGA/VGA DOS palette, Classic DOS text role defaults,
//! user-configurable Modern entry colour schemes, search match highlight colours,
//! and application theme modes.

use egui::Color32;
use norton_guide::parser::ColourAttribute;
use serde::{Deserialize, Serialize};

/// Authentic 16-colour MS-DOS palette (matching AgiNG's `COLOUR_MAP`).
pub const DEFAULT_DOS_PALETTE: [[u8; 3]; 16] = [
    [0x00, 0x00, 0x00], // 0x0 Black
    [0x00, 0x00, 0xAA], // 0x1 Blue
    [0x00, 0xAA, 0x00], // 0x2 Green
    [0x00, 0xAA, 0xAA], // 0x3 Cyan
    [0xAA, 0x00, 0x00], // 0x4 Red
    [0xAA, 0x00, 0xAA], // 0x5 Magenta
    [0xAA, 0x55, 0x00], // 0x6 Brown
    [0xAA, 0xAA, 0xAA], // 0x7 Light Grey
    [0x55, 0x55, 0x55], // 0x8 Dark Grey
    [0x55, 0x55, 0xFF], // 0x9 Light Blue
    [0x55, 0xFF, 0x55], // 0xA Light Green
    [0x55, 0xFF, 0xFF], // 0xB Light Cyan
    [0xFF, 0x55, 0x55], // 0xC Light Red
    [0xFF, 0x55, 0xFF], // 0xD Light Magenta
    [0xFF, 0xFF, 0x55], // 0xE Yellow
    [0xFF, 0xFF, 0xFF], // 0xF White
];

/// Human-readable names for the 16 DOS colour slots (used in Preferences).
pub const DOS_COLOUR_NAMES: [&str; 16] = [
    "0: Black",
    "1: Blue",
    "2: Green",
    "3: Cyan",
    "4: Red",
    "5: Magenta",
    "6: Brown",
    "7: Light Grey",
    "8: Dark Grey",
    "9: Light Blue",
    "A: Light Green",
    "B: Light Cyan",
    "C: Light Red",
    "D: Light Magenta",
    "E: Yellow",
    "F: White",
];

// Named RGB defaults for Modern Dark entry view
pub const DEFAULT_MODERN_DARK_CANVAS_BG: [u8; 3] = [24, 26, 32];
pub const DEFAULT_MODERN_DARK_NORMAL_FG: [u8; 3] = [228, 232, 238];
pub const DEFAULT_MODERN_DARK_BOLD_FG: [u8; 3] = [255, 224, 130];
pub const DEFAULT_MODERN_DARK_UNDERLINE_FG: [u8; 3] = [122, 214, 240];
pub const DEFAULT_MODERN_DARK_SELECTED_BG: [u8; 3] = [46, 68, 102];
pub const DEFAULT_MODERN_DARK_HOVERED_BG: [u8; 3] = [36, 44, 58];

// Named RGB defaults for Modern Light entry view
pub const DEFAULT_MODERN_LIGHT_CANVAS_BG: [u8; 3] = [250, 250, 248];
pub const DEFAULT_MODERN_LIGHT_NORMAL_FG: [u8; 3] = [30, 34, 42];
pub const DEFAULT_MODERN_LIGHT_BOLD_FG: [u8; 3] = [16, 62, 138];
pub const DEFAULT_MODERN_LIGHT_UNDERLINE_FG: [u8; 3] = [0, 110, 130];
pub const DEFAULT_MODERN_LIGHT_SELECTED_BG: [u8; 3] = [210, 228, 252];
pub const DEFAULT_MODERN_LIGHT_HOVERED_BG: [u8; 3] = [235, 241, 248];

// Named RGB defaults for in-entry search match highlights
pub const DEFAULT_SEARCH_ACTIVE_FG: [u8; 3] = [0, 0, 0];
pub const DEFAULT_SEARCH_ACTIVE_BG: [u8; 3] = [255, 168, 38];
pub const DEFAULT_SEARCH_MATCH_FG: [u8; 3] = [0, 0, 0];
pub const DEFAULT_SEARCH_MATCH_BG: [u8; 3] = [255, 240, 120];

// Luminance-aware hover tint constants for Classic DOS Short-entry links
const HOVER_LIGHTEN_STEP: [u8; 3] = [24, 24, 36];
const HOVER_DARKEN_STEP: [u8; 3] = [28, 28, 28];
const LUMINANCE_LIGHT_THRESHOLD: u32 = 160;

#[inline]
pub const fn rgb_to_color32([r, g, b]: [u8; 3]) -> Color32 {
    Color32::from_rgb(r, g, b)
}

/// Produce a subtle hover tint for `base`, lightening dark backgrounds and darkening
/// bright backgrounds so hover feedback remains visible for any configured Classic DOS background.
pub fn tint_for_hover(base: Color32) -> Color32 {
    let luminance =
        (u32::from(base.r()) * 299 + u32::from(base.g()) * 587 + u32::from(base.b()) * 114) / 1000;
    if luminance >= LUMINANCE_LIGHT_THRESHOLD {
        Color32::from_rgb(
            base.r().saturating_sub(HOVER_DARKEN_STEP[0]),
            base.g().saturating_sub(HOVER_DARKEN_STEP[1]),
            base.b().saturating_sub(HOVER_DARKEN_STEP[2]),
        )
    } else {
        Color32::from_rgb(
            base.r().saturating_add(HOVER_LIGHTEN_STEP[0]),
            base.g().saturating_add(HOVER_LIGHTEN_STEP[1]),
            base.b().saturating_add(HOVER_LIGHTEN_STEP[2]),
        )
    }
}

/// Editable 16-colour DOS palette stored in application configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DosPalette {
    pub colors: [[u8; 3]; 16],
}

impl Default for DosPalette {
    fn default() -> Self {
        Self {
            colors: DEFAULT_DOS_PALETTE,
        }
    }
}

impl DosPalette {
    /// Look up a 4-bit DOS colour index (0..15) as an `egui::Color32`.
    #[inline]
    pub fn color(&self, index: u8) -> Color32 {
        rgb_to_color32(self.colors[(index & 0x0F) as usize])
    }

    /// Decode a DOS colour attribute (`^aXX`) into `(foreground, background)`.
    #[inline]
    pub fn decode_attr(&self, attr: ColourAttribute) -> (Color32, Color32) {
        let fg = self.color(attr.foreground());
        let bg = self.color(attr.background());
        (fg, bg)
    }

    /// Reset all 16 entries back to the standard CGA/EGA/VGA palette.
    pub fn reset(&mut self) {
        self.colors = DEFAULT_DOS_PALETTE;
    }
}

/// Role-to-DOS-colour-slot mapping for Classic Norton Guide mode,
/// defaulting to WEG's `TwegLibNGColours.defaultColours` assignments.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ClassicColourRoles {
    pub normal_fg: u8,
    pub normal_bg: u8,
    pub bold_fg: u8,
    pub bold_bg: u8,
    pub underline_fg: u8,
    pub underline_bg: u8,
    pub reverse_fg: u8,
    pub reverse_bg: u8,
    pub selected_fg: u8,
    pub selected_bg: u8,
}

impl Default for ClassicColourRoles {
    fn default() -> Self {
        Self {
            normal_fg: 15,    // Bright White
            normal_bg: 1,     // Blue
            bold_fg: 14,      // Yellow
            bold_bg: 1,       // Blue
            underline_fg: 13, // Light Magenta
            underline_bg: 1,  // Blue
            reverse_fg: 15,   // Bright White
            reverse_bg: 4,    // Red
            selected_fg: 15,  // Bright White
            selected_bg: 4,   // Red
        }
    }
}

impl ClassicColourRoles {
    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

/// User-configurable entry colours used when Classic DOS View is disabled.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ModernEntryColours {
    pub canvas_bg: [u8; 3],
    pub normal_fg: [u8; 3],
    pub bold_fg: [u8; 3],
    pub underline_fg: [u8; 3],
    pub selected_bg: [u8; 3],
    pub hovered_bg: [u8; 3],
}

impl Default for ModernEntryColours {
    fn default() -> Self {
        Self::default_dark()
    }
}

impl ModernEntryColours {
    pub const fn default_dark() -> Self {
        Self {
            canvas_bg: DEFAULT_MODERN_DARK_CANVAS_BG,
            normal_fg: DEFAULT_MODERN_DARK_NORMAL_FG,
            bold_fg: DEFAULT_MODERN_DARK_BOLD_FG,
            underline_fg: DEFAULT_MODERN_DARK_UNDERLINE_FG,
            selected_bg: DEFAULT_MODERN_DARK_SELECTED_BG,
            hovered_bg: DEFAULT_MODERN_DARK_HOVERED_BG,
        }
    }

    pub const fn default_light() -> Self {
        Self {
            canvas_bg: DEFAULT_MODERN_LIGHT_CANVAS_BG,
            normal_fg: DEFAULT_MODERN_LIGHT_NORMAL_FG,
            bold_fg: DEFAULT_MODERN_LIGHT_BOLD_FG,
            underline_fg: DEFAULT_MODERN_LIGHT_UNDERLINE_FG,
            selected_bg: DEFAULT_MODERN_LIGHT_SELECTED_BG,
            hovered_bg: DEFAULT_MODERN_LIGHT_HOVERED_BG,
        }
    }

    pub fn reset_dark(&mut self) {
        *self = Self::default_dark();
    }

    pub fn reset_light(&mut self) {
        *self = Self::default_light();
    }

    #[inline]
    pub fn canvas_bg(&self) -> Color32 {
        rgb_to_color32(self.canvas_bg)
    }

    #[inline]
    pub fn normal_fg(&self) -> Color32 {
        rgb_to_color32(self.normal_fg)
    }

    #[inline]
    pub fn bold_fg(&self) -> Color32 {
        rgb_to_color32(self.bold_fg)
    }

    #[inline]
    pub fn underline_fg(&self) -> Color32 {
        rgb_to_color32(self.underline_fg)
    }

    #[inline]
    pub fn selected_bg(&self) -> Color32 {
        rgb_to_color32(self.selected_bg)
    }

    #[inline]
    pub fn hovered_bg(&self) -> Color32 {
        rgb_to_color32(self.hovered_bg)
    }
}

/// User-configurable colours for in-entry search match highlights (both Classic & Modern views).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SearchHighlightColours {
    pub active_fg: [u8; 3],
    pub active_bg: [u8; 3],
    pub match_fg: [u8; 3],
    pub match_bg: [u8; 3],
}

impl Default for SearchHighlightColours {
    fn default() -> Self {
        Self {
            active_fg: DEFAULT_SEARCH_ACTIVE_FG,
            active_bg: DEFAULT_SEARCH_ACTIVE_BG,
            match_fg: DEFAULT_SEARCH_MATCH_FG,
            match_bg: DEFAULT_SEARCH_MATCH_BG,
        }
    }
}

impl SearchHighlightColours {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    #[inline]
    pub fn active_fg(&self) -> Color32 {
        rgb_to_color32(self.active_fg)
    }

    #[inline]
    pub fn active_bg(&self) -> Color32 {
        rgb_to_color32(self.active_bg)
    }

    #[inline]
    pub fn match_fg(&self) -> Color32 {
        rgb_to_color32(self.match_fg)
    }

    #[inline]
    pub fn match_bg(&self) -> Color32 {
        rgb_to_color32(self.match_bg)
    }
}

/// Overall UI chrome theme preference.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ThemeMode {
    #[default]
    System,
    Dark,
    Light,
}

impl ThemeMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::System => "System",
            Self::Dark => "Dark",
            Self::Light => "Light",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hover_tint_lightens_dark_and_darkens_light_backgrounds() {
        let dark_blue = rgb_to_color32(DEFAULT_DOS_PALETTE[1]);
        let tinted_blue = tint_for_hover(dark_blue);
        assert!(tinted_blue.b() > dark_blue.b());

        let white = rgb_to_color32(DEFAULT_DOS_PALETTE[15]);
        let tinted_white = tint_for_hover(white);
        assert!(tinted_white.r() < white.r());
        assert_ne!(tinted_white, white);
    }

    #[test]
    fn modern_and_search_colours_reset_to_named_defaults() {
        let mut dark = ModernEntryColours::default_dark();
        dark.canvas_bg = [1, 2, 3];
        dark.reset_dark();
        assert_eq!(dark.canvas_bg, DEFAULT_MODERN_DARK_CANVAS_BG);

        let mut light = ModernEntryColours::default_light();
        light.bold_fg = [9, 9, 9];
        light.reset_light();
        assert_eq!(light.bold_fg, DEFAULT_MODERN_LIGHT_BOLD_FG);

        let mut hl = SearchHighlightColours {
            active_bg: [10, 20, 30],
            ..Default::default()
        };
        hl.reset();
        assert_eq!(hl.active_bg, DEFAULT_SEARCH_ACTIVE_BG);
    }
}
