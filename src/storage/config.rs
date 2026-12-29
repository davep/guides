//! Persistent user preferences (`config.json`).

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::render::fonts::BUNDLED_FONT_NAME;
use crate::render::palette::{
    ClassicColourRoles, DosPalette, ModernEntryColours, SearchHighlightColours, ThemeMode,
};

/// Which side of the main window the Guide Directory / Bookmarks sidebar docks to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum SidebarSide {
    #[default]
    Left,
    Right,
}

/// Application preferences persisted in `config.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub theme: ThemeMode,
    pub classic_dos_view: bool,
    pub dos_palette: DosPalette,
    pub classic_roles: ClassicColourRoles,
    pub modern_dark_colours: ModernEntryColours,
    pub modern_light_colours: ModernEntryColours,
    pub search_highlight_colours: SearchHighlightColours,
    pub font_family: String,
    pub font_size: f32,
    pub use_system_ui_font: bool,

    pub sidebar_visible: bool,
    pub sidebar_side: SidebarSide,
    pub sidebar_width: f32,
    pub sidebar_active_tab: SidebarTab,

    /// In-entry search preference from WEG: prefer start-of-line hits in Short entries.
    pub short_entry_prefer_bol: bool,

    /// Default global search toggles remembered across sessions.
    pub search_all_guides: bool,
    pub search_case_sensitive: bool,
    pub search_use_regex: bool,
    pub search_include_short: bool,
    pub search_include_long: bool,

    /// Sticky last-used directories for native file dialogs.
    pub last_open_dir: Option<PathBuf>,
    pub last_add_dir: Option<PathBuf>,
    pub last_export_dir: Option<PathBuf>,
}

/// Which tab is active in the sidebar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum SidebarTab {
    #[default]
    Directory,
    Bookmarks,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            theme: ThemeMode::System,
            classic_dos_view: true,
            dos_palette: DosPalette::default(),
            classic_roles: ClassicColourRoles::default(),
            modern_dark_colours: ModernEntryColours::default_dark(),
            modern_light_colours: ModernEntryColours::default_light(),
            search_highlight_colours: SearchHighlightColours::default(),
            font_family: BUNDLED_FONT_NAME.to_string(),
            font_size: 14.0,
            use_system_ui_font: true,
            sidebar_visible: true,
            sidebar_side: SidebarSide::Left,
            sidebar_width: 260.0,
            sidebar_active_tab: SidebarTab::Directory,
            short_entry_prefer_bol: false,
            search_all_guides: true,
            search_case_sensitive: false,
            search_use_regex: false,
            search_include_short: true,
            search_include_long: true,
            last_open_dir: None,
            last_add_dir: None,
            last_export_dir: None,
        }
    }
}

impl AppConfig {
    /// Return the configured Modern entry colour scheme matching the current UI brightness.
    pub fn modern_colours(&self, dark_mode: bool) -> &ModernEntryColours {
        if dark_mode {
            &self.modern_dark_colours
        } else {
            &self.modern_light_colours
        }
    }
}
