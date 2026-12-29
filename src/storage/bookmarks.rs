//! Named bookmarks pointing to specific entries inside Norton Guide files (`bookmarks.json`).

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// A user-saved bookmark to a specific Norton Guide entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bookmark {
    pub id: u64,
    pub name: String,
    pub guide_path: PathBuf,
    pub guide_title: String,
    pub entry_offset: u64,
    pub line_index: Option<usize>,
}

/// Persistent collection of bookmarks.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct BookmarkStore {
    next_id: u64,
    pub items: Vec<Bookmark>,
    pub filter: String,
}

impl BookmarkStore {
    /// Add a new bookmark and return its assigned ID.
    pub fn add(
        &mut self,
        name: String,
        guide_path: PathBuf,
        guide_title: String,
        entry_offset: u64,
        line_index: Option<usize>,
    ) -> u64 {
        self.next_id = self.next_id.saturating_add(1).max(1);
        let id = self.next_id;
        self.items.push(Bookmark {
            id,
            name,
            guide_path,
            guide_title,
            entry_offset,
            line_index,
        });
        id
    }

    /// Rename an existing bookmark.
    pub fn rename(&mut self, id: u64, new_name: String) -> bool {
        if let Some(bm) = self.items.iter_mut().find(|b| b.id == id) {
            bm.name = new_name;
            true
        } else {
            false
        }
    }

    /// Delete a bookmark by ID.
    pub fn remove(&mut self, id: u64) -> bool {
        let before = self.items.len();
        self.items.retain(|b| b.id != id);
        self.items.len() != before
    }

    /// Return bookmarks matching `self.filter` (case-insensitive substring on name or guide title).
    pub fn filtered(&self) -> Vec<&Bookmark> {
        let needle = self.filter.trim().to_lowercase();
        if needle.is_empty() {
            return self.items.iter().collect();
        }
        self.items
            .iter()
            .filter(|b| {
                b.name.to_lowercase().contains(&needle)
                    || b.guide_title.to_lowercase().contains(&needle)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bookmark_crud_and_filter() {
        let mut store = BookmarkStore::default();
        let id1 = store.add(
            "Alert()".into(),
            PathBuf::from("/tmp/clipper.ng"),
            "Clipper 5.2".into(),
            1024,
            Some(0),
        );
        let id2 = store.add(
            "DOS Int 21h".into(),
            PathBuf::from("/tmp/dos.ng"),
            "DOS Tech".into(),
            2048,
            None,
        );

        assert_eq!(store.items.len(), 2);
        assert!(store.rename(id1, "Clipper Alert()".into()));
        assert_eq!(store.items[0].name, "Clipper Alert()");

        store.filter = "int 21".into();
        let matches = store.filtered();
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].id, id2);

        assert!(store.remove(id1));
        assert_eq!(store.items.len(), 1);
    }
}
