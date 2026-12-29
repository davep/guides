//! Standard 16-colour CGA/EGA/VGA DOS palette and application theme modes.

use egui::Color32;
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
        let [r, g, b] = self.colors[(index & 0x0F) as usize];
        Color32::from_rgb(r, g, b)
    }

    /// Decode an 8-bit DOS colour attribute (`^aXX`) into `(foreground, background)`.
    #[inline]
    pub fn decode_attr(&self, attr: u8) -> (Color32, Color32) {
        let fg = self.color(attr & 0x0F);
        let bg = self.color((attr >> 4) & 0x0F);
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
