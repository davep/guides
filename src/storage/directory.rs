//! Persistent Guide Directory (`directory.json`) — manages the user's
//! registered collection of Norton Guide files.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use norton_guide::Header;
use serde::{Deserialize, Serialize};

use crate::guide_engine::display_title;

/// Sort order for the Guide Directory list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum DirectorySort {
    #[default]
    TitleAsc,
    TitleDesc,
    FileNameAsc,
}

impl DirectorySort {
    pub fn label(self) -> &'static str {
        match self {
            Self::TitleAsc => "Title (A-Z)",
            Self::TitleDesc => "Title (Z-A)",
            Self::FileNameAsc => "Filename (A-Z)",
        }
    }
}

/// A single Norton Guide registered in the user's Guide Directory.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegisteredGuide {
    pub title: String,
    pub path: PathBuf,
}

impl RegisteredGuide {
    /// Display name: title if present, else filename.
    pub fn display_title(&self) -> &str {
        let trimmed = self.title.trim();
        if !trimmed.is_empty() {
            trimmed
        } else {
            self.path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("Untitled Guide")
        }
    }

    /// Short filename for compact badges and search results.
    pub fn file_name(&self) -> String {
        self.path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| self.path.display().to_string())
    }
}

/// Collection of registered Norton Guides plus sticky directory UI state.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GuideDirectory {
    pub guides: Vec<RegisteredGuide>,
    pub sort: DirectorySort,
    pub filter: String,
}

impl GuideDirectory {
    /// Add a single `.ng` file after validating its Norton Guide header.
    /// Returns `Ok(true)` if newly added, `Ok(false)` if already present.
    pub fn add_file(&mut self, path: impl AsRef<Path>) -> Result<bool, String> {
        let path = canonicalize_or_keep(path.as_ref());
        if self.guides.iter().any(|g| paths_equal(&g.path, &path)) {
            return Ok(false);
        }

        let header = Header::open(&path)
            .map_err(|err| format!("Could not read {}: {err}", path.display()))?;

        self.guides.push(RegisteredGuide {
            title: display_title(header.title(), &path),
            path,
        });
        self.apply_sort();
        Ok(true)
    }

    /// Recursively scan a folder for valid `.ng` files and register any new ones.
    /// Returns `(added_count, skipped_count)`.
    pub fn add_folder(&mut self, root: impl AsRef<Path>) -> (usize, usize) {
        let mut existing: HashSet<PathBuf> = self
            .guides
            .iter()
            .map(|g| canonicalize_or_keep(&g.path))
            .collect();

        let mut candidates = Vec::new();
        collect_ng_files(root.as_ref(), &mut candidates);

        let mut added = 0usize;
        let mut skipped = 0usize;

        for path in candidates {
            let norm = canonicalize_or_keep(&path);
            if existing.contains(&norm) {
                skipped += 1;
                continue;
            }
            if let Ok(header) = Header::open(&norm) {
                existing.insert(norm.clone());
                self.guides.push(RegisteredGuide {
                    title: display_title(header.title(), &norm),
                    path: norm,
                });
                added += 1;
            } else {
                skipped += 1;
            }
        }

        if added > 0 {
            self.apply_sort();
        }
        (added, skipped)
    }

    /// Remove a guide by path.
    pub fn remove_by_path(&mut self, path: &Path) -> bool {
        let before = self.guides.len();
        self.guides.retain(|g| !paths_equal(&g.path, path));
        self.guides.len() != before
    }

    /// Remove any entries whose files no longer exist on disk. Returns count removed.
    pub fn prune_missing(&mut self) -> usize {
        let before = self.guides.len();
        self.guides.retain(|g| g.path.is_file());
        before - self.guides.len()
    }

    /// Sort the guide list according to `self.sort`.
    pub fn apply_sort(&mut self) {
        match self.sort {
            DirectorySort::TitleAsc => self.guides.sort_by(|a, b| {
                a.display_title()
                    .to_lowercase()
                    .cmp(&b.display_title().to_lowercase())
                    .then_with(|| a.path.cmp(&b.path))
            }),
            DirectorySort::TitleDesc => self.guides.sort_by(|a, b| {
                b.display_title()
                    .to_lowercase()
                    .cmp(&a.display_title().to_lowercase())
                    .then_with(|| a.path.cmp(&b.path))
            }),
            DirectorySort::FileNameAsc => self.guides.sort_by(|a, b| {
                a.file_name()
                    .to_lowercase()
                    .cmp(&b.file_name().to_lowercase())
                    .then_with(|| a.path.cmp(&b.path))
            }),
        }
    }

    /// Return filtered guides matching `self.filter` (case-insensitive substring on title or filename).
    pub fn filtered(&self) -> Vec<&RegisteredGuide> {
        let needle = self.filter.trim().to_lowercase();
        if needle.is_empty() {
            return self.guides.iter().collect();
        }
        self.guides
            .iter()
            .filter(|g| {
                g.display_title().to_lowercase().contains(&needle)
                    || g.file_name().to_lowercase().contains(&needle)
            })
            .collect()
    }
}

fn canonicalize_or_keep(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

fn paths_equal(a: &Path, b: &Path) -> bool {
    if a == b {
        return true;
    }
    canonicalize_or_keep(a) == canonicalize_or_keep(b)
}

fn collect_ng_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_ng_files(&path, out);
        } else if path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("ng"))
        {
            out.push(path);
        }
    }
}
