//! Per-guide Back/Forward navigation history stack.

use serde::{Deserialize, Serialize};

/// A single navigable position inside a Norton Guide.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct NavPoint {
    pub offset: u64,
    pub selected_line: Option<usize>,
}

/// Bounded Back/Forward navigation stack for an open guide instance.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct NavHistory {
    back: Vec<NavPoint>,
    forward: Vec<NavPoint>,
}

const MAX_HISTORY_LEN: usize = 256;

impl NavHistory {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn can_go_back(&self) -> bool {
        !self.back.is_empty()
    }

    pub fn can_go_forward(&self) -> bool {
        !self.forward.is_empty()
    }

    /// Record the current location before jumping to a new offset.
    /// Clears the forward stack and avoids duplicating consecutive identical offsets.
    pub fn push(&mut self, current: NavPoint) {
        if self.back.last().is_some_and(|p| p.offset == current.offset) {
            if let Some(last) = self.back.last_mut() {
                last.selected_line = current.selected_line;
            }
        } else {
            self.back.push(current);
            if self.back.len() > MAX_HISTORY_LEN {
                self.back.remove(0);
            }
        }
        self.forward.clear();
    }

    /// Navigate backwards: pushes `current` onto forward stack and pops from back stack.
    pub fn go_back(&mut self, current: NavPoint) -> Option<NavPoint> {
        let target = self.back.pop()?;
        self.forward.push(current);
        Some(target)
    }

    /// Navigate forwards: pushes `current` onto back stack and pops from forward stack.
    pub fn go_forward(&mut self, current: NavPoint) -> Option<NavPoint> {
        let target = self.forward.pop()?;
        self.back.push(current);
        Some(target)
    }

    pub fn clear(&mut self) {
        self.back.clear();
        self.forward.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn back_and_forward_round_trip() {
        let mut hist = NavHistory::new();
        assert!(!hist.can_go_back());
        assert!(!hist.can_go_forward());

        let p1 = NavPoint {
            offset: 100,
            selected_line: Some(2),
        };
        let p2 = NavPoint {
            offset: 200,
            selected_line: Some(5),
        };
        let p3 = NavPoint {
            offset: 300,
            selected_line: None,
        };

        hist.push(p1);
        hist.push(p2);
        assert!(hist.can_go_back());
        assert!(!hist.can_go_forward());

        assert_eq!(hist.go_back(p3), Some(p2));
        assert!(hist.can_go_forward());
        assert_eq!(hist.go_back(p2), Some(p1));
        assert!(!hist.can_go_back());

        assert_eq!(hist.go_forward(p1), Some(p2));
        assert_eq!(hist.go_forward(p2), Some(p3));
        assert!(!hist.can_go_forward());
    }

    #[test]
    fn push_clears_forward_stack() {
        let mut hist = NavHistory::new();
        let p1 = NavPoint {
            offset: 10,
            selected_line: None,
        };
        let p2 = NavPoint {
            offset: 20,
            selected_line: None,
        };
        let p3 = NavPoint {
            offset: 30,
            selected_line: None,
        };

        hist.push(p1);
        assert_eq!(hist.go_back(p2), Some(p1));
        assert!(hist.can_go_forward());

        hist.push(p1);
        assert!(!hist.can_go_forward());
        assert_eq!(hist.go_back(p3), Some(p1));
    }
}
