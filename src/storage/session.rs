//! Sticky UI session state (`session.json`): dock layout, open guide tabs,
//! detached OS windows with geometry, navigation histories, and global search state.

use std::collections::HashMap;
use std::path::PathBuf;

use egui_dock::{DockState, Node, NodeIndex, TabIndex, Tree};
use serde::{Deserialize, Serialize};

use crate::guide_engine::NavHistory;
use crate::search::SearchHit;

/// Unique identifier for an open guide tab or detached OS window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct GuideInstanceId(pub u64);

/// Serializable outer rectangle of a detached OS window.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WindowRect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl WindowRect {
    pub fn from_egui_rect(rect: egui::Rect) -> Self {
        Self {
            x: rect.min.x,
            y: rect.min.y,
            width: rect.width(),
            height: rect.height(),
        }
    }
}

/// Pure-JSON representation of the main window's split/tab docking tree.
///
/// Storing our own layout tree avoids `serde_json` failures on `egui::Rect::NOTHING`
/// (`f32::INFINITY` / `NEG_INFINITY`) embedded inside `egui_dock::DockState`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub enum SavedDockNode {
    #[default]
    Empty,
    Leaf {
        tabs: Vec<GuideInstanceId>,
        active: usize,
    },
    Horizontal {
        fraction: f32,
        left: Box<SavedDockNode>,
        right: Box<SavedDockNode>,
    },
    Vertical {
        fraction: f32,
        top: Box<SavedDockNode>,
        bottom: Box<SavedDockNode>,
    },
}

impl SavedDockNode {
    /// Capture the main surface of an `egui_dock::DockState` into a pure-JSON tree.
    pub fn from_dock_state(dock: &DockState<GuideInstanceId>) -> Self {
        let tree = dock.main_surface();
        if tree.is_empty() {
            return Self::Empty;
        }
        Self::from_tree_node(tree, NodeIndex::root())
    }

    fn from_tree_node(tree: &Tree<GuideInstanceId>, idx: NodeIndex) -> Self {
        let Some(node) = tree.iter().nth(idx.0) else {
            return Self::Empty;
        };
        match node {
            Node::Empty => Self::Empty,
            Node::Leaf(leaf) => {
                if leaf.tabs.is_empty() {
                    Self::Empty
                } else {
                    Self::Leaf {
                        tabs: leaf.tabs.clone(),
                        active: leaf.active.0.min(leaf.tabs.len() - 1),
                    }
                }
            }
            Node::Horizontal(split) => {
                let left = Self::from_tree_node(tree, idx.left());
                let right = Self::from_tree_node(tree, idx.right());
                match (left, right) {
                    (Self::Empty, other) | (other, Self::Empty) => other,
                    (left, right) => Self::Horizontal {
                        fraction: split.fraction.clamp(0.05, 0.95),
                        left: Box::new(left),
                        right: Box::new(right),
                    },
                }
            }
            Node::Vertical(split) => {
                let top = Self::from_tree_node(tree, idx.left());
                let bottom = Self::from_tree_node(tree, idx.right());
                match (top, bottom) {
                    (Self::Empty, other) | (other, Self::Empty) => other,
                    (top, bottom) => Self::Vertical {
                        fraction: split.fraction.clamp(0.05, 0.95),
                        top: Box::new(top),
                        bottom: Box::new(bottom),
                    },
                }
            }
        }
    }

    /// Rebuild an `egui_dock::DockState` from this saved tree, preserving all
    /// horizontal/vertical splits, split ratios, tab ordering, and active tabs.
    pub fn into_dock_state(self) -> DockState<GuideInstanceId> {
        let mut dock = DockState::new(Vec::new());
        if matches!(self, Self::Empty) {
            return dock;
        }
        Self::populate_tree(dock.main_surface_mut(), NodeIndex::root(), self);
        dock
    }

    fn populate_tree(tree: &mut Tree<GuideInstanceId>, idx: NodeIndex, node: SavedDockNode) {
        match node {
            SavedDockNode::Empty => {}
            SavedDockNode::Leaf { tabs, active } => {
                if tabs.is_empty() {
                    return;
                }
                let active_idx = active.min(tabs.len() - 1);
                let mut leaf = egui_dock::LeafNode::new(tabs);
                leaf.active = TabIndex(active_idx);
                if idx == NodeIndex::root() && tree.is_empty() {
                    // Initialize root leaf directly via `DockState` constructor-like push.
                    let mut iter = leaf.tabs.into_iter();
                    if let Some(first) = iter.next() {
                        tree.push_to_first_leaf(first);
                        for tab in iter {
                            tree.push_to_first_leaf(tab);
                        }
                        if let Some(Node::Leaf(root_leaf)) = tree.root_node_mut() {
                            root_leaf.active = TabIndex(active_idx);
                        }
                    }
                } else if let Some(slot) = tree.iter_mut().nth(idx.0) {
                    *slot = Node::Leaf(leaf);
                }
            }
            SavedDockNode::Horizontal {
                fraction,
                left,
                right,
            } => {
                // Ensure `idx` exists as a placeholder leaf so we can split it cleanly.
                let placeholder = GuideInstanceId(u64::MAX);
                if idx == NodeIndex::root() && tree.is_empty() {
                    tree.push_to_first_leaf(placeholder);
                }
                let [left_idx, right_idx] =
                    tree.split_right(idx, fraction.clamp(0.05, 0.95), vec![placeholder]);
                Self::populate_tree(tree, left_idx, *left);
                Self::populate_tree(tree, right_idx, *right);
            }
            SavedDockNode::Vertical {
                fraction,
                top,
                bottom,
            } => {
                let placeholder = GuideInstanceId(u64::MAX);
                if idx == NodeIndex::root() && tree.is_empty() {
                    tree.push_to_first_leaf(placeholder);
                }
                let [top_idx, bottom_idx] =
                    tree.split_below(idx, fraction.clamp(0.05, 0.95), vec![placeholder]);
                Self::populate_tree(tree, top_idx, *top);
                Self::populate_tree(tree, bottom_idx, *bottom);
            }
        }
    }
}

/// Persisted inline current-entry find bar state for an open guide instance.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct InEntryFindSnapshot {
    pub open: bool,
    pub query: String,
    pub case_sensitive: bool,
    pub use_regex: bool,
}

/// Persisted reading position & navigation state of a single open guide instance.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct GuideSessionSnapshot {
    pub path: PathBuf,
    pub current_offset: Option<u64>,
    pub selected_line: Option<usize>,
    pub scroll_x: f32,
    pub scroll_y: f32,
    pub history: NavHistory,
    pub find: InEntryFindSnapshot,
}

impl Default for GuideSessionSnapshot {
    fn default() -> Self {
        Self {
            path: PathBuf::new(),
            current_offset: None,
            selected_line: None,
            scroll_x: 0.0,
            scroll_y: 0.0,
            history: NavHistory::new(),
            find: InEntryFindSnapshot::default(),
        }
    }
}

/// Persisted state of a detached native OS guide window.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DetachedWindowSnapshot {
    pub instance_id: GuideInstanceId,
    pub rect: Option<WindowRect>,
}

/// Persisted state of the Global Search panel (including last hits, like AgiNG).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GlobalSearchSnapshot {
    pub panel_open: bool,
    pub panel_height: f32,
    pub query: String,
    pub hits: Vec<SearchHit>,
    pub last_status: String,
}

/// Complete sticky UI session saved to `session.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SessionState {
    pub next_instance_id: u64,
    pub dock_layout: SavedDockNode,
    pub instances: HashMap<GuideInstanceId, GuideSessionSnapshot>,
    pub detached_windows: Vec<DetachedWindowSnapshot>,
    pub last_focused_instance: Option<GuideInstanceId>,
    pub global_search: GlobalSearchSnapshot,
}

impl Default for SessionState {
    fn default() -> Self {
        Self {
            next_instance_id: 1,
            dock_layout: SavedDockNode::Empty,
            instances: HashMap::new(),
            detached_windows: Vec::new(),
            last_focused_instance: None,
            global_search: GlobalSearchSnapshot {
                panel_open: false,
                panel_height: 240.0,
                query: String::new(),
                hits: Vec::new(),
                last_status: String::new(),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::{read_json_or_default, write_json_atomic};

    #[test]
    fn session_state_with_splits_and_detached_round_trips() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("session.json");

        let id1 = GuideInstanceId(1);
        let id2 = GuideInstanceId(2);
        let id3 = GuideInstanceId(3);

        let mut dock = DockState::new(vec![id1]);
        dock.main_surface_mut()
            .split_right(NodeIndex::root(), 0.4, vec![id2]);

        let saved_layout = SavedDockNode::from_dock_state(&dock);
        let mut session = SessionState {
            next_instance_id: 4,
            dock_layout: saved_layout.clone(),
            ..Default::default()
        };
        session.instances.insert(
            id1,
            GuideSessionSnapshot {
                path: PathBuf::from("/tmp/a.ng"),
                current_offset: Some(525),
                selected_line: Some(3),
                scroll_x: 0.0,
                scroll_y: 42.5,
                ..Default::default()
            },
        );
        session.instances.insert(
            id2,
            GuideSessionSnapshot {
                path: PathBuf::from("/tmp/b.ng"),
                current_offset: Some(900),
                ..Default::default()
            },
        );
        session.instances.insert(
            id3,
            GuideSessionSnapshot {
                path: PathBuf::from("/tmp/c.ng"),
                current_offset: Some(1200),
                ..Default::default()
            },
        );
        session.detached_windows.push(DetachedWindowSnapshot {
            instance_id: id3,
            rect: Some(WindowRect {
                x: 100.0,
                y: 120.0,
                width: 800.0,
                height: 600.0,
            }),
        });

        write_json_atomic(&file, &session).unwrap();
        let restored: SessionState = read_json_or_default(&file);
        assert_eq!(restored.next_instance_id, 4);
        assert_eq!(restored.instances.len(), 3);
        assert_eq!(restored.instances[&id1].current_offset, Some(525));
        assert_eq!(restored.detached_windows.len(), 1);
        assert_eq!(restored.detached_windows[0].instance_id, id3);

        // Verify DockState reconstruction preserves splits and tabs.
        let rebuilt_dock = restored.dock_layout.clone().into_dock_state();
        let round_tripped_layout = SavedDockNode::from_dock_state(&rebuilt_dock);
        assert_eq!(round_tripped_layout, saved_layout);
    }
}
