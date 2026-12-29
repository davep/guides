//! Atomic JSON persistence for configuration, guide directory, bookmarks,
//! and full sticky UI session state.

pub mod bookmarks;
pub mod config;
pub mod directory;
pub mod session;

use std::fs;
use std::path::{Path, PathBuf};

use directories::ProjectDirs;
use serde::Serialize;
use serde::de::DeserializeOwned;
use thiserror::Error;

pub use bookmarks::{Bookmark, BookmarkStore};
pub use config::{AppConfig, SidebarSide, SidebarTab};
pub use directory::{DirectorySort, GuideDirectory, RegisteredGuide};
pub use session::{
    DetachedWindowSnapshot, GlobalSearchSnapshot, GuideInstanceId, GuideSessionSnapshot,
    InEntryFindSnapshot, SavedDockNode, SessionState, WindowRect,
};

#[derive(Debug, Error)]
pub enum StorageError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("JSON serialization error: {0}")]
    Json(#[from] serde_json::Error),
}

/// Cross-platform config & data directory locations for `guides`.
#[derive(Debug, Clone)]
pub struct StoragePaths {
    pub config_dir: PathBuf,
    pub data_dir: PathBuf,
}

impl StoragePaths {
    /// Resolve idiomatic OS locations via `directories::ProjectDirs`,
    /// falling back to a local `.guides` folder if home lookup fails.
    pub fn resolve() -> Self {
        if let Some(proj) = ProjectDirs::from("org", "davep", "guides") {
            Self {
                config_dir: proj.config_dir().to_path_buf(),
                data_dir: proj.data_dir().to_path_buf(),
            }
        } else {
            let fallback = PathBuf::from(".guides");
            Self {
                config_dir: fallback.clone(),
                data_dir: fallback,
            }
        }
    }

    /// Construct custom storage paths (used in tests).
    pub fn from_dir(dir: impl AsRef<Path>) -> Self {
        let root = dir.as_ref().to_path_buf();
        Self {
            config_dir: root.join("config"),
            data_dir: root.join("data"),
        }
    }

    pub fn config_file(&self) -> PathBuf {
        self.config_dir.join("config.json")
    }

    pub fn directory_file(&self) -> PathBuf {
        self.data_dir.join("directory.json")
    }

    pub fn bookmarks_file(&self) -> PathBuf {
        self.data_dir.join("bookmarks.json")
    }

    pub fn session_file(&self) -> PathBuf {
        self.data_dir.join("session.json")
    }
}

/// Atomically write a serializable value as pretty-printed JSON (write `.tmp` then rename).
pub fn write_json_atomic<T: Serialize>(path: &Path, value: &T) -> Result<(), StorageError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }

    let tmp_path = path.with_extension("json.tmp");
    let json = serde_json::to_string_pretty(value)?;
    fs::write(&tmp_path, json)?;

    // On Windows `fs::rename` fails if destination exists; remove destination first if needed.
    if cfg!(windows) && path.exists() {
        let _ = fs::remove_file(path);
    }
    fs::rename(&tmp_path, path)?;
    Ok(())
}

/// Read and deserialize JSON from `path`, returning `T::default()` if the file does not exist
/// or cannot be parsed (logging a warning to stderr on corruption rather than crashing).
pub fn read_json_or_default<T: DeserializeOwned + Default>(path: &Path) -> T {
    match fs::read_to_string(path) {
        Ok(contents) => match serde_json::from_str(&contents) {
            Ok(parsed) => parsed,
            Err(err) => {
                eprintln!(
                    "guides: warning: failed to parse {}: {err}; using defaults",
                    path.display()
                );
                T::default()
            }
        },
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => T::default(),
        Err(err) => {
            eprintln!(
                "guides: warning: failed to read {}: {err}; using defaults",
                path.display()
            );
            T::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atomic_json_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let paths = StoragePaths::from_dir(dir.path());

        let cfg = AppConfig {
            classic_dos_view: false,
            font_size: 16.5,
            ..Default::default()
        };

        write_json_atomic(&paths.config_file(), &cfg).unwrap();
        let loaded: AppConfig = read_json_or_default(&paths.config_file());
        assert_eq!(loaded, cfg);
    }

    #[test]
    fn corrupt_json_falls_back_to_default() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("bad.json");
        fs::write(&file, "{ not valid json").unwrap();
        let loaded: AppConfig = read_json_or_default(&file);
        assert_eq!(loaded, AppConfig::default());
    }
}
