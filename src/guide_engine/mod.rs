//! Core Norton Guide reading abstraction built on top of `norton-guide`.
//!
//! Isolates all direct calls to `norton-guide`, normalizes optional offsets,
//! guards EOF/bounds before reading entries, and provides per-guide navigation
//! history and safe sequential iteration for background search.

pub mod entry;
pub mod handle;
pub mod history;

pub use entry::{EntryKind, EntryLine, LoadedEntry, SeeAlsoItem};
pub use handle::{
    EntryIterator, GuideError, GuideHandle, GuideMenu, GuideMenuItem, GuideMetadata,
    normalize_offset,
};
pub use history::{NavHistory, NavPoint};
