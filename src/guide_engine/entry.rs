//! Render-cached representations of Norton Guide entries and lines.

use norton_guide::entry::parent::EntryParent;
use norton_guide::entry::{Entry, Link, Long, Short};

use crate::render::ng_text::{StyledSpan, parse_ng_line};

/// The kind of a Norton Guide content entry (`Short` or `Long`).
///
/// Retained as a dedicated 2-variant enum with `serde` support for `SearchHit`
/// persistence in `session.json`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum EntryKind {
    Short,
    Long,
}

impl EntryKind {
    /// Classify a loaded `norton_guide::entry::Entry`.
    pub fn from_entry(entry: &Entry) -> Self {
        if entry.is_short() {
            Self::Short
        } else {
            Self::Long
        }
    }

    /// Short display label for status bars and search result badges.
    pub fn label(self) -> &'static str {
        match self {
            Self::Short => "Short",
            Self::Long => "Long",
        }
    }
}

/// A single line inside a loaded entry, with pre-parsed DOS colour spans
/// and plain stripped text cached for rendering, searching, and copying.
#[derive(Debug, Clone)]
pub struct EntryLine {
    /// Raw Norton Guide line string (with `^a`/`^b`/`^r`/`^u` codes intact).
    pub raw: String,
    /// Plain Unicode text with control codes removed (CP437 already decoded).
    pub plain: String,
    /// Pre-parsed styled spans ready for layout/rendering.
    pub spans: Vec<StyledSpan>,
    /// Target offset when this line belongs to a Short entry and links to another entry.
    pub link_offset: Option<u32>,
}

impl EntryLine {
    /// Build an `EntryLine` from raw NG source text and an optional link offset.
    pub fn new(raw: String, link_offset: Option<u32>) -> Self {
        let (plain, spans) = parse_ng_line(&raw);
        Self {
            raw,
            plain,
            spans,
            link_offset,
        }
    }
}

/// A fully loaded and render-cached Norton Guide entry (either Short or Long).
#[derive(Debug, Clone)]
pub struct LoadedEntry {
    pub offset: u64,
    pub kind: EntryKind,
    pub previous: Option<u32>,
    pub next: Option<u32>,
    pub parent: EntryParent,
    pub lines: Vec<EntryLine>,
    pub see_also: Vec<Link>,
}

impl LoadedEntry {
    /// Convert a `norton_guide::entry::Entry` into a render-cached `LoadedEntry`.
    pub fn from_entry(entry: Entry) -> Self {
        match entry {
            Entry::Short(short) => Self::from_short(short),
            Entry::Long(long) => Self::from_long(long),
        }
    }

    fn from_short(short: Short) -> Self {
        let lines = short
            .links()
            .map(|(raw, target)| EntryLine::new(raw.to_string(), target))
            .collect();

        Self {
            offset: short.common.offset,
            kind: EntryKind::Short,
            previous: short.common.previous,
            next: short.common.next,
            parent: short.common.parent,
            lines,
            see_also: Vec::new(),
        }
    }

    fn from_long(long: Long) -> Self {
        let lines = long
            .lines
            .into_iter()
            .map(|raw| EntryLine::new(raw, None))
            .collect();

        let see_also = long
            .see_also
            .map(|sa| {
                sa.items()
                    .iter()
                    .filter(|link| link.offset.is_some())
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();

        Self {
            offset: long.common.offset,
            kind: EntryKind::Long,
            previous: long.common.previous,
            next: long.common.next,
            parent: long.common.parent,
            lines,
            see_also,
        }
    }

    /// Return the entire entry as plain text separated by newlines.
    pub fn plain_text(&self) -> String {
        self.lines
            .iter()
            .map(|l| l.plain.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Return the entire entry as raw NG source separated by newlines.
    pub fn source_text(&self) -> String {
        self.lines
            .iter()
            .map(|l| l.raw.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Best-effort single-line title preview for bookmarks and UI labels.
    pub fn preview_title(&self) -> String {
        self.lines
            .iter()
            .map(|l| l.plain.trim())
            .find(|s| !s.is_empty())
            .unwrap_or("(untitled entry)")
            .to_string()
    }
}
