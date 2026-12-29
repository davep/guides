//! DOS colour palette, Norton Guide text span parser, `egui` `LayoutJob`
//! builder, and bundled + system monospace font management.

pub mod fonts;
pub mod ng_text;
pub mod palette;

pub use fonts::{FontCatalog, apply_guide_font};
pub use ng_text::{GuideRenderStyle, StyledSpan, TextStyle, build_line_layout_job, parse_ng_line};
pub use palette::{ClassicColourRoles, DEFAULT_DOS_PALETTE, DosPalette, ThemeMode};
