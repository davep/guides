//! Norton Guide viewing helpers built on top of `norton-guide`.
//!
//! Provides render-cached entries (`LoadedEntry` / `EntryLine`), per-guide
//! navigation history (`NavHistory`), and lightweight credits metadata
//! (`GuideCredits`) backed directly by `norton_guide::Header`.

pub mod entry;
pub mod history;

use std::path::{Path, PathBuf};

use norton_guide::Header;

pub use entry::{EntryKind, EntryLine, LoadedEntry};
pub use history::{NavHistory, NavPoint};

/// Display name for a Norton Guide: the trimmed header title if non-empty,
/// otherwise the file name (or `"Untitled Guide"`).
pub fn display_title(title: &str, path: &Path) -> String {
    let trimmed = title.trim();
    if !trimmed.is_empty() {
        trimmed.to_string()
    } else {
        path.file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Untitled Guide".to_string())
    }
}

/// Lightweight immutable snapshot passed to the Guide Credits dialog
/// (backed directly by `norton_guide::Header`, requiring no open file handle).
#[derive(Debug, Clone)]
pub struct GuideCredits {
    pub path: PathBuf,
    pub header: Header,
}

impl GuideCredits {
    pub fn new(path: PathBuf, header: Header) -> Self {
        Self { path, header }
    }

    pub fn display_title(&self) -> String {
        display_title(self.header.title(), &self.path)
    }

    pub fn credits_text(&self) -> String {
        self.header.credits_text()
    }
}
