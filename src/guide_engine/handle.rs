//! Safe wrapper around `norton_guide::NortonGuide` with metadata caching,
//! bounds-checked entry loading, and EOF-safe entry iteration.

use std::path::{Path, PathBuf};

use norton_guide::entry::EntryType;
use norton_guide::{NortonGuide, NortonGuideError};
use thiserror::Error;

use crate::guide_engine::entry::LoadedEntry;

/// Normalize a raw Norton Guide 32-bit offset (`0` and `u32::MAX` mean absent).
#[inline]
pub fn normalize_offset(offset: u32) -> Option<u32> {
    match offset {
        0 | u32::MAX => None,
        valid => Some(valid),
    }
}

/// Errors returned by the `guide_engine` layer.
#[derive(Debug, Error)]
pub enum GuideError {
    #[error("Norton Guide error: {0}")]
    NortonGuide(#[from] NortonGuideError),

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("entry offset {offset} is out of bounds (file length {file_len})")]
    OffsetOutOfBounds { offset: u64, file_len: u64 },

    #[error("unexpected or unsupported entry type {found} at offset {offset}")]
    InvalidEntryType { offset: u64, found: u16 },
}

/// A single prompt item within a guide's menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuideMenuItem {
    pub prompt: String,
    pub offset: u32,
}

/// A top-level menu defined in a Norton Guide file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuideMenu {
    pub title: String,
    pub items: Vec<GuideMenuItem>,
}

/// Cached immutable header & menu metadata for an open guide.
#[derive(Debug, Clone)]
pub struct GuideMetadata {
    pub path: PathBuf,
    pub title: String,
    pub credits: [String; 5],
    pub made_with: String,
    pub magic_string: String,
    pub first_entry_offset: u64,
    pub file_len: u64,
    pub menus: Vec<GuideMenu>,
}

impl GuideMetadata {
    /// Display name: the guide title if non-empty, otherwise the file stem.
    pub fn display_title(&self) -> String {
        let trimmed = self.title.trim();
        if !trimmed.is_empty() {
            trimmed.to_string()
        } else {
            self.path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "Untitled Guide".to_string())
        }
    }

    /// Plain-text credits block for display and clipboard copy.
    pub fn credits_text(&self) -> String {
        self.credits.join("\n")
    }
}

/// An open Norton Guide handle with cached metadata and bounds-checked entry access.
#[derive(Debug)]
pub struct GuideHandle {
    guide: NortonGuide,
    metadata: GuideMetadata,
}

impl GuideHandle {
    /// Open a Norton Guide file, validate its header, and cache its metadata & menus.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, GuideError> {
        let path_ref = path.as_ref();
        let file_len = std::fs::metadata(path_ref)?.len();
        let mut guide = NortonGuide::open(path_ref)?;
        let first_entry_offset = guide.reader().position()?;

        let mut menus = Vec::with_capacity(guide.menu_count() as usize);
        for i in 0..guide.menu_count() as usize {
            if let Some(menu) = guide.menu(i) {
                let mut items = Vec::with_capacity(menu.prompt_count() as usize);
                for j in 0..menu.prompt_count() as usize {
                    if let (Some(prompt), Some(offset)) = (menu.prompt(j), menu.offset(j))
                        && let Some(valid_offset) = normalize_offset(offset)
                    {
                        items.push(GuideMenuItem {
                            prompt: prompt.to_string(),
                            offset: valid_offset,
                        });
                    }
                }
                menus.push(GuideMenu {
                    title: menu.title().to_string(),
                    items,
                });
            }
        }

        let metadata = GuideMetadata {
            path: guide.path().to_path_buf(),
            title: guide.title().to_string(),
            credits: guide.credits().clone(),
            made_with: guide.made_with().to_string(),
            magic_string: guide.magic_string(),
            first_entry_offset,
            file_len,
            menus,
        };

        Ok(Self { guide, metadata })
    }

    /// Lightweight metadata inspection without keeping the handle around.
    pub fn read_metadata(path: impl AsRef<Path>) -> Result<GuideMetadata, GuideError> {
        Ok(Self::open(path)?.metadata)
    }

    /// Cached guide metadata (title, credits, menus, offsets).
    pub fn metadata(&self) -> &GuideMetadata {
        &self.metadata
    }

    /// Load the first entry of the guide (immediately after header & menus).
    pub fn load_first_entry(&mut self) -> Result<LoadedEntry, GuideError> {
        self.load_entry_at(self.metadata.first_entry_offset)
    }

    /// Safely load the entry at the given byte offset.
    ///
    /// Guards against EOF and invalid entry type IDs before delegating to
    /// `NortonGuide::load()`, avoiding panics on malformed/truncated files.
    pub fn load_entry_at(&mut self, offset: u64) -> Result<LoadedEntry, GuideError> {
        if offset + 2 > self.metadata.file_len {
            return Err(GuideError::OffsetOutOfBounds {
                offset,
                file_len: self.metadata.file_len,
            });
        }

        self.guide.reader().goto(offset)?;
        let raw_type = self.guide.reader().read_encrypted_word()?;
        match EntryType::try_from(raw_type) {
            Ok(EntryType::Short | EntryType::Long) => {}
            _ => {
                return Err(GuideError::InvalidEntryType {
                    offset,
                    found: raw_type,
                });
            }
        }

        self.guide.reader().goto(offset)?;
        let entry = self.guide.load()?;
        Ok(LoadedEntry::from_raw(entry))
    }

    /// Create a sequential iterator over all entries in this guide starting from
    /// `first_entry_offset`. Intended for background search workers.
    pub fn iter_entries(&mut self) -> Result<EntryIterator<'_>, GuideError> {
        let cursor = self.metadata.first_entry_offset;
        self.guide.reader().goto(cursor)?;
        Ok(EntryIterator {
            handle: self,
            cursor,
            finished: false,
        })
    }
}

/// Safe sequential iterator over every Short and Long entry in a Norton Guide.
pub struct EntryIterator<'a> {
    handle: &'a mut GuideHandle,
    cursor: u64,
    finished: bool,
}

impl Iterator for EntryIterator<'_> {
    type Item = Result<LoadedEntry, GuideError>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.finished || self.cursor + 2 > self.handle.metadata.file_len {
            self.finished = true;
            return None;
        }

        // Peek entry type to cleanly stop at EOF / trailing padding or skip menus.
        if self.handle.guide.reader().goto(self.cursor).is_err() {
            self.finished = true;
            return None;
        }

        let raw_type = match self.handle.guide.reader().read_encrypted_word() {
            Ok(t) => t,
            Err(_) => {
                self.finished = true;
                return None;
            }
        };

        let Ok(entry_type) = EntryType::try_from(raw_type) else {
            self.finished = true;
            return None;
        };

        // Rewind to `cursor` so `load()` / `skip()` see the full entry header.
        if let Err(err) = self.handle.guide.reader().goto(self.cursor) {
            self.finished = true;
            return Some(Err(err.into()));
        }

        let item = match entry_type {
            EntryType::Short | EntryType::Long => match self.handle.guide.load() {
                Ok(raw) => Some(Ok(LoadedEntry::from_raw(raw))),
                Err(err) => {
                    self.finished = true;
                    return Some(Err(err.into()));
                }
            },
            EntryType::Menu => None,
        };

        // Advance cursor to the next entry via `skip()`.
        match self.handle.guide.skip() {
            Ok(_) => match self.handle.guide.reader().position() {
                Ok(next_pos) if next_pos > self.cursor => {
                    self.cursor = next_pos;
                }
                _ => {
                    self.finished = true;
                }
            },
            Err(_) => {
                self.finished = true;
            }
        }

        match item {
            Some(entry) => Some(entry),
            None => self.next(),
        }
    }
}
