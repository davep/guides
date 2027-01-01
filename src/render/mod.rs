//! DOS colour palette, Norton Guide text span parser, `egui` `LayoutJob`
//! builder, and bundled + system monospace font management.

pub mod fonts;
pub mod ng_text;
pub mod palette;
pub mod platform_style;

pub use fonts::{FontCatalog, apply_guide_font};
pub use ng_text::{GuideRenderStyle, StyledSpan, TextStyle, build_line_layout_job, parse_ng_line};
pub use palette::{
    ClassicColourRoles, DEFAULT_DOS_PALETTE, DosPalette, ModernEntryColours,
    SearchHighlightColours, ThemeMode, tint_for_hover,
};
pub use platform_style::{apply_platform_style, paint_text_edit_focus_ring};
