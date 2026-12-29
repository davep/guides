//! Norton Guide control-code parser (`^aXX`, `^b`, `^r`, `^u`, `^n`, `^cXX`, `^^`)
//! and `egui::text::LayoutJob` builder supporting Classic DOS and Modern themes
//! plus inline search match highlighting.

use std::ops::Range;

use egui::text::LayoutJob;
use egui::{Color32, FontFamily, FontId, Stroke, TextFormat};
use norton_guide::parser::{ColourAttribute, ParseEvent, Parser};

use crate::render::fonts::{GUIDE_BOLD_FONT_FAMILY, GUIDE_FONT_FAMILY};
use crate::render::palette::{
    ClassicColourRoles, DosPalette, ModernEntryColours, SearchHighlightColours, tint_for_hover,
};

/// Text attribute active for a parsed span inside a Norton Guide line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextStyle {
    Normal,
    Bold,
    Reverse,
    Underline,
    /// Explicit DOS foreground/background attribute (`^aXX`).
    DosColour(ColourAttribute),
}

/// A contiguous run of Unicode text with a single Norton Guide style.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StyledSpan {
    pub text: String,
    pub style: TextStyle,
}

/// Parse a raw Norton Guide line into `(plain_text, styled_spans)`.
///
/// Adjacent text events sharing the same `TextStyle` are coalesced to keep
/// rendering fast and memory usage small.
pub fn parse_ng_line(raw: &str) -> (String, Vec<StyledSpan>) {
    let mut plain = String::with_capacity(raw.len());
    let mut spans: Vec<StyledSpan> = Vec::new();
    let mut current_style = TextStyle::Normal;

    for event in Parser::new(raw) {
        match event {
            ParseEvent::Text(slice) => {
                if slice.is_empty() {
                    continue;
                }
                plain.push_str(slice);
                if let Some(last) = spans.last_mut()
                    && last.style == current_style
                {
                    last.text.push_str(slice);
                } else {
                    spans.push(StyledSpan {
                        text: slice.to_string(),
                        style: current_style,
                    });
                }
            }
            ParseEvent::Colour(attr) => {
                current_style = TextStyle::DosColour(attr);
            }
            ParseEvent::Normal => {
                current_style = TextStyle::Normal;
            }
            ParseEvent::Bold(enabled) => {
                current_style = if enabled {
                    TextStyle::Bold
                } else {
                    TextStyle::Normal
                };
            }
            ParseEvent::Reverse(enabled) => {
                current_style = if enabled {
                    TextStyle::Reverse
                } else {
                    TextStyle::Normal
                };
            }
            ParseEvent::Underline(enabled) => {
                current_style = if enabled {
                    TextStyle::Underline
                } else {
                    TextStyle::Normal
                };
            }
        }
    }

    (plain, spans)
}

/// Resolved colours and typography settings for rendering an entry line.
#[derive(Debug, Clone)]
pub struct GuideRenderStyle<'a> {
    pub palette: &'a DosPalette,
    pub classic_roles: &'a ClassicColourRoles,
    pub modern_colours: &'a ModernEntryColours,
    pub search_highlights: &'a SearchHighlightColours,
    pub classic_dos: bool,
    pub font_size: f32,
}

impl GuideRenderStyle<'_> {
    /// Background fill for the entry canvas.
    pub fn canvas_background(&self) -> Color32 {
        if self.classic_dos {
            self.palette.color(self.classic_roles.normal_bg)
        } else {
            self.modern_colours.canvas_bg()
        }
    }

    /// Background fill for a selected/highlighted row.
    pub fn selected_row_background(&self) -> Color32 {
        if self.classic_dos {
            self.palette.color(self.classic_roles.selected_bg)
        } else {
            self.modern_colours.selected_bg()
        }
    }

    /// Background fill for a hovered Short-entry link row.
    pub fn hovered_row_background(&self) -> Color32 {
        if self.classic_dos {
            tint_for_hover(self.palette.color(self.classic_roles.normal_bg))
        } else {
            self.modern_colours.hovered_bg()
        }
    }

    /// Default foreground colour for normal text.
    pub fn default_fg(&self) -> Color32 {
        if self.classic_dos {
            self.palette.color(self.classic_roles.normal_fg)
        } else {
            self.modern_colours.normal_fg()
        }
    }

    /// Compute `(foreground, background, underline, use_bold_font)` for a given `TextStyle`.
    ///
    /// When `row_selected` is true, the row highlight always wins over in-guide colour
    /// attributes (`^aXX`) and reverse-video (`^r`): every span uses the highlight
    /// foreground over `Color32::TRANSPARENT` so the uniform full-width highlight bar
    /// painted by `guide_view` is never obscured or broken up by span backgrounds.
    pub fn resolve_style(
        &self,
        style: TextStyle,
        row_selected: bool,
    ) -> (Color32, Color32, bool, bool) {
        if row_selected {
            let fg = if self.classic_dos {
                self.palette.color(self.classic_roles.selected_fg)
            } else {
                self.default_fg()
            };
            let underline = matches!(style, TextStyle::Underline);
            let bold = matches!(style, TextStyle::Bold);
            return (fg, Color32::TRANSPARENT, underline, bold);
        }

        let base_bg = Color32::TRANSPARENT;

        let (fg, mut bg, underline, bold) = if self.classic_dos {
            let r = self.classic_roles;
            let role_bg = |bg_slot: u8| {
                if bg_slot == r.normal_bg {
                    Color32::TRANSPARENT
                } else {
                    self.palette.color(bg_slot)
                }
            };

            match style {
                TextStyle::Normal => (self.palette.color(r.normal_fg), base_bg, false, false),
                TextStyle::Bold => (
                    self.palette.color(r.bold_fg),
                    role_bg(r.bold_bg),
                    false,
                    true,
                ),
                TextStyle::Underline => (
                    self.palette.color(r.underline_fg),
                    role_bg(r.underline_bg),
                    true,
                    false,
                ),
                TextStyle::Reverse => (
                    self.palette.color(r.reverse_fg),
                    self.palette.color(r.reverse_bg),
                    false,
                    false,
                ),
                TextStyle::DosColour(attr) => {
                    let (fg, bg) = self.palette.decode_attr(attr);
                    (fg, bg, false, false)
                }
            }
        } else {
            match style {
                TextStyle::Normal => (self.default_fg(), base_bg, false, false),
                TextStyle::Bold => (self.modern_colours.bold_fg(), base_bg, false, true),
                TextStyle::Underline => (self.modern_colours.underline_fg(), base_bg, true, false),
                TextStyle::Reverse => (self.canvas_background(), self.default_fg(), false, false),
                TextStyle::DosColour(attr) => {
                    let (fg, bg) = self.palette.decode_attr(attr);
                    (fg, bg, false, false)
                }
            }
        };

        // Avoid redundant span background fill when it matches the underlying canvas fill.
        if bg == self.canvas_background() {
            bg = Color32::TRANSPARENT;
        }

        (fg, bg, underline, bold)
    }
}

/// Build an unwrapped monospace `LayoutJob` for a single Norton Guide line,
/// optionally overlaying in-entry search match highlights (byte ranges in `plain`).
pub fn build_line_layout_job(
    spans: &[StyledSpan],
    style: &GuideRenderStyle<'_>,
    row_selected: bool,
    highlights: &[Range<usize>],
    active_highlight: Option<&Range<usize>>,
) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.wrap.max_width = f32::INFINITY;

    let normal_font = FontId::new(style.font_size, FontFamily::Name(GUIDE_FONT_FAMILY.into()));
    let bold_font = FontId::new(
        style.font_size,
        FontFamily::Name(GUIDE_BOLD_FONT_FAMILY.into()),
    );

    let mut plain_cursor = 0usize;

    for span in spans {
        let span_start = plain_cursor;
        let span_end = span_start + span.text.len();
        plain_cursor = span_end;

        let (fg, bg, underline, is_bold) = style.resolve_style(span.style, row_selected);
        let font_id = if is_bold {
            bold_font.clone()
        } else {
            normal_font.clone()
        };

        let make_format = |fg: Color32, bg: Color32| TextFormat {
            font_id: font_id.clone(),
            color: fg,
            background: bg,
            expand_bg: 0.0,
            underline: if underline {
                Stroke::new(1.0, fg)
            } else {
                Stroke::NONE
            },
            ..Default::default()
        };

        if highlights.is_empty() {
            job.append(&span.text, 0.0, make_format(fg, bg));
            continue;
        }

        // Split this span cleanly across any overlapping search match ranges.
        let mut local_pos = span_start;
        for hl in highlights {
            if hl.end <= local_pos {
                continue;
            }
            if hl.start >= span_end {
                break;
            }

            let overlap_start = hl.start.max(local_pos);
            let overlap_end = hl.end.min(span_end);

            if overlap_start > local_pos {
                let slice = &span.text[(local_pos - span_start)..(overlap_start - span_start)];
                job.append(slice, 0.0, make_format(fg, bg));
            }

            if overlap_end > overlap_start {
                let is_active = active_highlight.is_some_and(|a| a == hl);
                let (hl_fg, hl_bg) = if is_active {
                    (
                        style.search_highlights.active_fg(),
                        style.search_highlights.active_bg(),
                    )
                } else {
                    (
                        style.search_highlights.match_fg(),
                        style.search_highlights.match_bg(),
                    )
                };
                let slice = &span.text[(overlap_start - span_start)..(overlap_end - span_start)];
                job.append(slice, 0.0, make_format(hl_fg, hl_bg));
            }

            local_pos = overlap_end;
        }

        if local_pos < span_end {
            let slice = &span.text[(local_pos - span_start)..];
            job.append(slice, 0.0, make_format(fg, bg));
        }
    }

    // Preserve empty line height so blank lines in entries keep vertical spacing.
    if job.text.is_empty() {
        job.append(
            " ",
            0.0,
            TextFormat {
                font_id: normal_font,
                color: Color32::TRANSPARENT,
                ..Default::default()
            },
        );
    }

    job
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_colour_bold_underline_reverse_and_literal_caret() {
        let raw = "Hello ^a1EWorld^a1E ^bBold^b ^uUnder^u ^rRev^r ^^end";
        let (plain, spans) = parse_ng_line(raw);
        assert_eq!(plain, "Hello World Bold Under Rev ^end");

        assert_eq!(
            spans,
            vec![
                StyledSpan {
                    text: "Hello ".to_string(),
                    style: TextStyle::Normal,
                },
                StyledSpan {
                    text: "World".to_string(),
                    style: TextStyle::DosColour(ColourAttribute::from(0x1E)),
                },
                StyledSpan {
                    text: " ".to_string(),
                    style: TextStyle::Normal,
                },
                StyledSpan {
                    text: "Bold".to_string(),
                    style: TextStyle::Bold,
                },
                StyledSpan {
                    text: " ".to_string(),
                    style: TextStyle::Normal,
                },
                StyledSpan {
                    text: "Under".to_string(),
                    style: TextStyle::Underline,
                },
                StyledSpan {
                    text: " ".to_string(),
                    style: TextStyle::Normal,
                },
                StyledSpan {
                    text: "Rev".to_string(),
                    style: TextStyle::Reverse,
                },
                StyledSpan {
                    text: " ^end".to_string(),
                    style: TextStyle::Normal,
                },
            ]
        );
    }

    #[test]
    fn parses_ctrl_c_cp437_chars() {
        let (plain, spans) = parse_ng_line("^cC4^cC4^c41");
        assert_eq!(plain, "──A");
        assert_eq!(spans.len(), 1);
        assert_eq!(spans[0].style, TextStyle::Normal);
    }

    #[test]
    fn layout_job_splits_highlights_across_styled_spans() {
        let (_, spans) = parse_ng_line("abc^bdef^bghi");
        let palette = DosPalette::default();
        let roles = ClassicColourRoles::default();
        let modern = ModernEntryColours::default_dark();
        let search_hl = SearchHighlightColours::default();
        let style = GuideRenderStyle {
            palette: &palette,
            classic_roles: &roles,
            modern_colours: &modern,
            search_highlights: &search_hl,
            classic_dos: true,
            font_size: 14.0,
        };
        let target = 2..7; // crosses Normal("abc"), Bold("def"), Normal("ghi")
        let hl = std::slice::from_ref(&target);
        let job = build_line_layout_job(&spans, &style, false, hl, Some(&target));
        assert_eq!(job.text, "abcdefghi");
        // Expect 5 sections: "ab", "c", "def", "g", "hi"
        assert_eq!(job.sections.len(), 5);
        assert_eq!(job.sections[1].format.background, search_hl.active_bg());
        assert_eq!(job.sections[2].format.background, search_hl.active_bg());
        assert_eq!(job.sections[3].format.background, search_hl.active_bg());
        assert!(job.sections.iter().all(|s| s.format.expand_bg == 0.0));
    }

    #[test]
    fn selected_row_highlight_overrides_in_guide_colour_attributes() {
        let palette = DosPalette::default();
        let roles = ClassicColourRoles::default();
        let modern = ModernEntryColours::default_dark();
        let search_hl = SearchHighlightColours::default();

        for classic_dos in [true, false] {
            let style = GuideRenderStyle {
                palette: &palette,
                classic_roles: &roles,
                modern_colours: &modern,
                search_highlights: &search_hl,
                classic_dos,
                font_size: 14.0,
            };
            let expected_fg = if classic_dos {
                palette.color(roles.selected_fg)
            } else {
                modern.normal_fg()
            };

            for text_style in [
                TextStyle::Normal,
                TextStyle::Bold,
                TextStyle::Underline,
                TextStyle::Reverse,
                TextStyle::DosColour(ColourAttribute::from(0x2E)),
                TextStyle::DosColour(ColourAttribute::from(0x14)),
            ] {
                let (fg, bg, underline, bold) = style.resolve_style(text_style, true);
                assert_eq!(fg, expected_fg);
                assert_eq!(bg, Color32::TRANSPARENT);
                assert_eq!(underline, matches!(text_style, TextStyle::Underline));
                assert_eq!(bold, matches!(text_style, TextStyle::Bold));
            }
        }
    }
}
