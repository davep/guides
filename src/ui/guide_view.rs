//! Shared Norton Guide viewer rendered identically inside main-window tabs
//! and detached native OS windows.

use std::ops::Range;
use std::path::PathBuf;

use egui::text::{CCursor, CCursorRange};
use egui::{
    CursorIcon, Frame, Key, Layout, Margin, MenuBar, Order, Pos2, Rect, RichText, ScrollArea,
    Sense, Ui, Vec2,
};

use norton_guide::NortonGuide;
use norton_guide::entry::Link;

use crate::guide_engine::{
    EntryKind, GuideCredits, LoadedEntry, NavHistory, NavPoint, display_title,
};
use crate::render::{GuideRenderStyle, build_line_layout_job, paint_text_edit_focus_ring};
use crate::search::{EntryMatch, TextMatcher};
use crate::storage::{AppConfig, GuideInstanceId, GuideSessionSnapshot, InEntryFindSnapshot};
use crate::ui::AppAction;

/// Runtime state for the inline current-entry find bar.
#[derive(Debug, Clone, Default)]
pub struct InEntryFindState {
    pub open: bool,
    pub query: String,
    pub case_sensitive: bool,
    pub use_regex: bool,
    pub matches: Vec<EntryMatch>,
    pub active_match: Option<usize>,
    pub error: Option<String>,
    pub request_focus: bool,
}

impl InEntryFindState {
    pub fn from_snapshot(snap: InEntryFindSnapshot) -> Self {
        Self {
            open: snap.open,
            query: snap.query,
            case_sensitive: snap.case_sensitive,
            use_regex: snap.use_regex,
            ..Default::default()
        }
    }

    pub fn to_snapshot(&self) -> InEntryFindSnapshot {
        InEntryFindSnapshot {
            open: self.open,
            query: self.query.clone(),
            case_sensitive: self.case_sensitive,
            use_regex: self.use_regex,
        }
    }
}

/// How the entry scroll area should bring `selected_line` into view on the next frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ScrollTarget {
    #[default]
    None,
    /// Scroll minimally so the selected line is visible (Arrow / PgUp / PgDn / Home / End).
    Nearest,
    /// Center the selected line in the viewport (Find match / Bookmark / Search result jump).
    Center,
}

/// Keyboard/mouse navigation state for the active guide's `.ng` menu bar popup.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MenuNavState {
    pub menu_index: usize,
    pub item_index: usize,
}

/// Complete runtime state for one open Norton Guide tab or detached OS window.
pub struct GuideTabState {
    pub id: GuideInstanceId,
    pub path: PathBuf,
    pub guide: Option<NortonGuide>,
    pub load_error: Option<String>,
    pub current_entry: Option<LoadedEntry>,
    pub selected_line: Option<usize>,
    pub scroll_offset: Vec2,
    pub pending_scroll_restore: Option<Vec2>,
    pub scroll_target: ScrollTarget,
    /// Last measured visible row count and row height (used for PageUp / PageDown).
    visible_rows: usize,
    row_height: f32,
    pub history: NavHistory,
    pub find: InEntryFindState,
    /// Keyboard-navigable `.ng` guide menu popup state.
    pub menu_nav: Option<MenuNavState>,
    /// Keyboard-navigable See Also popup state (highlighted item index).
    pub see_also_nav: Option<usize>,
    /// Keeps track of the last rendered entry offset so find highlights stay synced.
    last_matched_offset: Option<u64>,
}

impl GuideTabState {
    /// Open a guide at the given offset (or first entry if `None`).
    pub fn open(
        id: GuideInstanceId,
        path: PathBuf,
        offset: Option<u64>,
        line: Option<usize>,
    ) -> Self {
        let mut state = Self {
            id,
            path,
            guide: None,
            load_error: None,
            current_entry: None,
            selected_line: line,
            scroll_offset: Vec2::ZERO,
            pending_scroll_restore: None,
            scroll_target: if line.is_some() {
                ScrollTarget::Center
            } else {
                ScrollTarget::None
            },
            visible_rows: 20,
            row_height: 18.0,
            history: NavHistory::new(),
            find: InEntryFindState::default(),
            menu_nav: None,
            see_also_nav: None,
            last_matched_offset: None,
        };
        state.reload(offset, line);
        state
    }

    /// Restore a guide tab from a persisted `GuideSessionSnapshot`.
    pub fn from_snapshot(id: GuideInstanceId, snap: GuideSessionSnapshot) -> Self {
        let mut state = Self {
            id,
            path: snap.path,
            guide: None,
            load_error: None,
            current_entry: None,
            selected_line: snap.selected_line,
            scroll_offset: Vec2::new(snap.scroll_x, snap.scroll_y),
            pending_scroll_restore: Some(Vec2::new(snap.scroll_x, snap.scroll_y)),
            scroll_target: ScrollTarget::None,
            visible_rows: 20,
            row_height: 18.0,
            history: snap.history,
            find: InEntryFindState::from_snapshot(snap.find),
            menu_nav: None,
            see_also_nav: None,
            last_matched_offset: None,
        };
        state.reload(snap.current_offset, snap.selected_line);
        state
    }

    /// Capture a serializable snapshot of this guide tab for `session.json`.
    pub fn to_snapshot(&self) -> GuideSessionSnapshot {
        GuideSessionSnapshot {
            path: self.path.clone(),
            current_offset: self.current_entry.as_ref().map(|e| e.offset),
            selected_line: self.selected_line,
            scroll_x: self.scroll_offset.x,
            scroll_y: self.scroll_offset.y,
            history: self.history.clone(),
            find: self.find.to_snapshot(),
        }
    }

    /// Open (or reopen) the underlying `.ng` file and load the requested entry.
    pub fn reload(&mut self, offset: Option<u64>, line: Option<usize>) {
        self.load_error = None;
        match NortonGuide::open(&self.path) {
            Ok(mut guide) => {
                let entry_res = match offset {
                    Some(off) => guide.load_at(off).or_else(|_| guide.load_first()),
                    None => guide.load_first(),
                };
                match entry_res {
                    Ok(raw) => {
                        let entry = LoadedEntry::from_entry(raw);
                        let clamped_line = line.filter(|&l| l < entry.lines.len()).or_else(|| {
                            if entry.kind == EntryKind::Short && !entry.lines.is_empty() {
                                Some(0)
                            } else {
                                None
                            }
                        });
                        self.current_entry = Some(entry);
                        self.selected_line = clamped_line;
                        self.guide = Some(guide);
                        self.last_matched_offset = None;
                    }
                    Err(err) => {
                        self.guide = Some(guide);
                        self.current_entry = None;
                        self.load_error = Some(format!("Failed to load entry: {err}"));
                    }
                }
            }
            Err(err) => {
                self.guide = None;
                self.current_entry = None;
                self.load_error = Some(format!("Could not open {}: {err}", self.path.display()));
            }
        }
    }

    /// Display title for tabs and OS window titles.
    pub fn display_title(&self) -> String {
        if let Some(guide) = &self.guide {
            display_title(guide.title(), &self.path)
        } else {
            self.path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "Guide".to_string())
        }
    }

    /// Snapshot of header & path metadata for the Guide Credits dialog.
    pub fn credits(&self) -> Option<GuideCredits> {
        self.guide
            .as_ref()
            .map(|g| GuideCredits::new(self.path.clone(), g.header().clone()))
    }

    /// Navigable prompt links (`offset.is_some()`) inside the given guide menu.
    pub fn navigable_menu_links(&self, menu_index: usize) -> Vec<&Link> {
        self.guide
            .as_ref()
            .and_then(|g| g.menus().get(menu_index))
            .map(|m| m.items().iter().filter(|l| l.offset.is_some()).collect())
            .unwrap_or_default()
    }

    /// Navigate to a specific byte offset inside this guide.
    pub fn navigate_to(
        &mut self,
        target_offset: u64,
        target_line: Option<usize>,
        push_history: bool,
    ) -> bool {
        let current_point = self.current_entry.as_ref().map(|e| NavPoint {
            offset: e.offset,
            selected_line: self.selected_line,
        });

        let Some(guide) = self.guide.as_mut() else {
            return false;
        };

        // If already on this entry, just update line selection & scroll.
        if let Some(entry) = &self.current_entry
            && entry.offset == target_offset
        {
            if let Some(line) = target_line
                && line < entry.lines.len()
            {
                self.selected_line = Some(line);
                self.scroll_target = ScrollTarget::Center;
            }
            return true;
        }

        match guide.load_at(target_offset) {
            Ok(raw) => {
                let entry = LoadedEntry::from_entry(raw);
                if push_history && let Some(point) = current_point {
                    self.history.push(point);
                }
                let line = target_line.filter(|&l| l < entry.lines.len()).or_else(|| {
                    if entry.kind == EntryKind::Short && !entry.lines.is_empty() {
                        Some(0)
                    } else {
                        None
                    }
                });
                self.current_entry = Some(entry);
                self.selected_line = line;
                self.scroll_offset = Vec2::ZERO;
                self.pending_scroll_restore = Some(Vec2::ZERO);
                self.scroll_target = if target_line.is_some() {
                    ScrollTarget::Center
                } else {
                    ScrollTarget::None
                };
                self.last_matched_offset = None;
                self.load_error = None;
                self.close_popups();
                true
            }
            Err(err) => {
                self.load_error = Some(format!("Failed to jump to offset {target_offset}: {err}"));
                false
            }
        }
    }

    pub fn go_back(&mut self) -> bool {
        let Some(current) = self.current_entry.as_ref().map(|e| NavPoint {
            offset: e.offset,
            selected_line: self.selected_line,
        }) else {
            return false;
        };
        if let Some(target) = self.history.go_back(current) {
            self.navigate_to(target.offset, target.selected_line, false)
        } else {
            false
        }
    }

    pub fn go_forward(&mut self) -> bool {
        let Some(current) = self.current_entry.as_ref().map(|e| NavPoint {
            offset: e.offset,
            selected_line: self.selected_line,
        }) else {
            return false;
        };
        if let Some(target) = self.history.go_forward(current) {
            self.navigate_to(target.offset, target.selected_line, false)
        } else {
            false
        }
    }

    pub fn go_parent(&mut self) -> bool {
        let Some(entry) = &self.current_entry else {
            return false;
        };
        let Some(parent_offset) = entry.parent.offset else {
            return false;
        };
        let parent_line = entry.parent.line.map(|l| l as usize);
        self.navigate_to(parent_offset as u64, parent_line, true)
    }

    pub fn go_previous(&mut self) -> bool {
        let prev = self.current_entry.as_ref().and_then(|e| e.previous);
        if let Some(offset) = prev {
            self.navigate_to(offset as u64, None, true)
        } else {
            false
        }
    }

    pub fn go_next(&mut self) -> bool {
        let next = self.current_entry.as_ref().and_then(|e| e.next);
        if let Some(offset) = next {
            self.navigate_to(offset as u64, None, true)
        } else {
            false
        }
    }

    pub fn go_home(&mut self) -> bool {
        let Some(first) = self.guide.as_ref().map(|g| g.first_entry_offset()) else {
            return false;
        };
        self.navigate_to(first, Some(0), true)
    }

    /// Recompute current-entry find matches whenever query/options/entry change.
    pub fn recompute_find_matches(&mut self, prefer_short_bol: bool) {
        self.find.matches.clear();
        self.find.error = None;
        self.find.active_match = None;

        let Some(entry) = &self.current_entry else {
            return;
        };
        self.last_matched_offset = Some(entry.offset);

        if self.find.query.is_empty() {
            return;
        }

        match TextMatcher::compile(
            &self.find.query,
            self.find.case_sensitive,
            self.find.use_regex,
        ) {
            Ok(matcher) => {
                self.find.matches =
                    matcher.find_in_entry(&entry.lines, entry.kind, prefer_short_bol);
                if !self.find.matches.is_empty() {
                    self.find.active_match = Some(0);
                    self.selected_line = Some(self.find.matches[0].line_index);
                    self.scroll_target = ScrollTarget::Center;
                }
            }
            Err(err) => {
                self.find.error = Some(err.to_string());
            }
        }
    }

    pub fn find_next(&mut self, prefer_short_bol: bool) {
        let entry_offset = self.current_entry.as_ref().map(|e| e.offset);
        if self.last_matched_offset != entry_offset {
            self.recompute_find_matches(prefer_short_bol);
            return;
        }
        if self.find.matches.is_empty() {
            return;
        }
        let next = match self.find.active_match {
            Some(i) => (i + 1) % self.find.matches.len(),
            None => 0,
        };
        self.find.active_match = Some(next);
        self.selected_line = Some(self.find.matches[next].line_index);
        self.scroll_target = ScrollTarget::Center;
    }

    pub fn find_prev(&mut self, prefer_short_bol: bool) {
        let entry_offset = self.current_entry.as_ref().map(|e| e.offset);
        if self.last_matched_offset != entry_offset {
            self.recompute_find_matches(prefer_short_bol);
            return;
        }
        if self.find.matches.is_empty() {
            return;
        }
        let len = self.find.matches.len();
        let prev = match self.find.active_match {
            Some(i) => (i + len - 1) % len,
            None => len - 1,
        };
        self.find.active_match = Some(prev);
        self.selected_line = Some(self.find.matches[prev].line_index);
        self.scroll_target = ScrollTarget::Center;
    }

    fn first_visible_line(&self) -> usize {
        if self.row_height > 0.0 {
            (self.scroll_offset.y / self.row_height).floor().max(0.0) as usize
        } else {
            0
        }
    }

    fn page_step(&self) -> isize {
        self.visible_rows.saturating_sub(1).max(1) as isize
    }

    /// Move selection up or down by `delta` lines.
    pub fn move_selection(&mut self, delta: isize) {
        let Some(entry) = &self.current_entry else {
            return;
        };
        if entry.lines.is_empty() {
            return;
        }
        let max_idx = entry.lines.len() - 1;
        let current =
            self.selected_line
                .unwrap_or_else(|| self.first_visible_line().min(max_idx)) as isize;
        let next = (current + delta).clamp(0, max_idx as isize) as usize;
        self.selected_line = Some(next);
        self.scroll_target = ScrollTarget::Nearest;
    }

    /// Jump to the first line of the current entry (`Home`).
    pub fn select_first_line(&mut self) {
        let Some(entry) = &self.current_entry else {
            return;
        };
        if entry.lines.is_empty() {
            return;
        }
        self.selected_line = Some(0);
        self.pending_scroll_restore = Some(Vec2::new(self.scroll_offset.x, 0.0));
        self.scroll_target = ScrollTarget::Nearest;
    }

    /// Jump to the last line of the current entry (`End`).
    pub fn select_last_line(&mut self) {
        let Some(entry) = &self.current_entry else {
            return;
        };
        if entry.lines.is_empty() {
            return;
        }
        self.selected_line = Some(entry.lines.len() - 1);
        self.scroll_target = ScrollTarget::Nearest;
    }

    /// Move up by one viewport page (`PageUp`).
    pub fn page_up(&mut self) {
        self.move_selection(-self.page_step());
    }

    /// Move down by one viewport page (`PageDown` / `Space` / `f`).
    pub fn page_down(&mut self) {
        self.move_selection(self.page_step());
    }

    /// Move up by half a viewport page (`u` / `Ctrl+U`).
    pub fn half_page_up(&mut self) {
        let half = (self.visible_rows / 2).max(1) as isize;
        self.move_selection(-half);
    }

    /// Move down by half a viewport page (`d` / `Ctrl+D`).
    pub fn half_page_down(&mut self) {
        let half = (self.visible_rows / 2).max(1) as isize;
        self.move_selection(half);
    }

    /// Scroll horizontally by `delta_x` points (`h` / `l` / `Left` / `Right`).
    pub fn scroll_horizontal(&mut self, delta_x: f32) {
        let next_x = (self.scroll_offset.x + delta_x).max(0.0);
        self.scroll_offset.x = next_x;
        self.pending_scroll_restore = Some(Vec2::new(next_x, self.scroll_offset.y));
    }

    /// Scroll horizontally back to column 0 (`0`).
    pub fn scroll_to_left_edge(&mut self) {
        self.scroll_offset.x = 0.0;
        self.pending_scroll_restore = Some(Vec2::new(0.0, self.scroll_offset.y));
    }

    /// True if either the keyboard Guide Menu or See Also popup is currently open.
    pub fn has_open_popup(&self) -> bool {
        self.menu_nav.is_some() || self.see_also_nav.is_some()
    }

    /// Dismiss any open Guide Menu or See Also popup.
    pub fn close_popups(&mut self) {
        self.menu_nav = None;
        self.see_also_nav = None;
    }

    /// Open (or toggle closed) the keyboard-navigable Guide Menu popup.
    pub fn open_guide_menu(&mut self) {
        if self.menu_nav.is_some() {
            self.menu_nav = None;
            return;
        }
        let has_menus = self.guide.as_ref().is_some_and(|g| !g.menus().is_empty());
        if has_menus {
            self.see_also_nav = None;
            self.menu_nav = Some(MenuNavState {
                menu_index: 0,
                item_index: 0,
            });
        }
    }

    /// Switch the open Guide Menu popup left/right by `delta` menus (wrapping).
    pub fn shift_guide_menu(&mut self, delta: isize) {
        let Some(guide) = &self.guide else {
            return;
        };
        let count = guide.menus().len();
        if count == 0 {
            return;
        }
        if let Some(nav) = &mut self.menu_nav {
            let next = (nav.menu_index as isize + delta).rem_euclid(count as isize) as usize;
            nav.menu_index = next;
            nav.item_index = 0;
        }
    }

    /// Move the highlighted item inside the open Guide Menu popup (wrapping).
    pub fn move_guide_menu_item(&mut self, delta: isize) {
        let Some(menu_index) = self.menu_nav.map(|nav| nav.menu_index) else {
            return;
        };
        let count = self.navigable_menu_links(menu_index).len();
        if count == 0 {
            return;
        }
        if let Some(nav) = &mut self.menu_nav {
            nav.item_index = (nav.item_index as isize + delta).rem_euclid(count as isize) as usize;
        }
    }

    /// Activate item `item_index` (or the currently highlighted item) in the open Guide Menu.
    pub fn activate_guide_menu_item(&mut self, item_override: Option<usize>) -> bool {
        let Some(nav) = self.menu_nav else {
            return false;
        };
        let idx = item_override.unwrap_or(nav.item_index);
        let offset = self
            .navigable_menu_links(nav.menu_index)
            .get(idx)
            .and_then(|item| item.offset)
            .map(u64::from);
        if let Some(target) = offset {
            self.menu_nav = None;
            self.navigate_to(target, None, true)
        } else {
            false
        }
    }

    /// Open (or toggle closed) the keyboard-navigable See Also popup.
    pub fn open_see_also(&mut self) {
        if self.see_also_nav.is_some() {
            self.see_also_nav = None;
            return;
        }
        let has_items = self
            .current_entry
            .as_ref()
            .is_some_and(|e| !e.see_also.is_empty());
        if has_items {
            self.menu_nav = None;
            self.see_also_nav = Some(0);
        }
    }

    /// Move the highlighted item inside the open See Also popup (wrapping).
    pub fn move_see_also_item(&mut self, delta: isize) {
        let Some(idx) = &mut self.see_also_nav else {
            return;
        };
        let count = self
            .current_entry
            .as_ref()
            .map(|e| e.see_also.len())
            .unwrap_or(0);
        if count == 0 {
            return;
        }
        *idx = (*idx as isize + delta).rem_euclid(count as isize) as usize;
    }

    /// Activate item `item_index` (or the currently highlighted item) in the open See Also popup.
    pub fn activate_see_also_item(&mut self, item_override: Option<usize>) -> bool {
        let Some(current) = self.see_also_nav else {
            return false;
        };
        let idx = item_override.unwrap_or(current);
        let offset = self
            .current_entry
            .as_ref()
            .and_then(|e| e.see_also.get(idx))
            .and_then(|item| item.offset)
            .map(u64::from);
        if let Some(target) = offset {
            self.see_also_nav = None;
            self.navigate_to(target, None, true)
        } else {
            false
        }
    }

    /// Activate the currently selected line if it is a Short-entry link.
    pub fn activate_selected_line(&mut self) -> bool {
        let target = self
            .current_entry
            .as_ref()
            .zip(self.selected_line)
            .and_then(|(entry, idx)| entry.lines.get(idx))
            .and_then(|line| line.link_offset);
        if let Some(offset) = target {
            self.navigate_to(offset as u64, None, true)
        } else {
            false
        }
    }
}

/// Render a complete Norton Guide viewer inside a tab or detached OS window.
pub fn show_guide_view(
    ui: &mut Ui,
    tab: &mut GuideTabState,
    config: &AppConfig,
    is_detached: bool,
    actions: &mut Vec<AppAction>,
) {
    // Keep in-entry find highlights synced if the entry changed externally.
    let current_offset = tab.current_entry.as_ref().map(|e| e.offset);
    if tab.find.open && !tab.find.query.is_empty() && tab.last_matched_offset != current_offset {
        tab.recompute_find_matches(config.short_entry_prefer_bol);
    }

    // Track focus whenever user interacts inside this guide view.
    if ui.rect_contains_pointer(ui.max_rect())
        && ui.input(|i| i.pointer.any_pressed() || !i.keys_down.is_empty())
    {
        actions.push(AppAction::FocusInstance(tab.id));
    }

    // 1. Guide-specific Norton Guide menu bar (from the `.ng` file's menus; keyboard-accessible via `m` / `F10`)
    let mut active_menu_anchor: Option<Rect> = None;
    let mut menu_bar_clicked = false;
    let guide_menus = tab
        .guide
        .as_ref()
        .map(|g| g.menus().to_vec())
        .unwrap_or_default();

    if !guide_menus.is_empty() {
        Frame::new()
            .inner_margin(Margin::symmetric(6, 2))
            .show(ui, |ui| {
                MenuBar::new().ui(ui, |ui| {
                    for (idx, menu) in guide_menus.iter().enumerate() {
                        let is_open = tab.menu_nav.is_some_and(|nav| nav.menu_index == idx);
                        let resp = ui
                            .selectable_label(is_open, menu.title())
                            .on_hover_text("Guide menu (press m or F10 for keyboard navigation)");
                        if is_open {
                            active_menu_anchor = Some(resp.rect);
                        }
                        if resp.clicked() {
                            menu_bar_clicked = true;
                            if is_open {
                                tab.menu_nav = None;
                            } else {
                                tab.see_also_nav = None;
                                tab.menu_nav = Some(MenuNavState {
                                    menu_index: idx,
                                    item_index: 0,
                                });
                                active_menu_anchor = Some(resp.rect);
                            }
                        } else if resp.hovered() && tab.menu_nav.is_some() && !is_open {
                            // Hovering across top-level guide menus switches smoothly while open.
                            tab.menu_nav = Some(MenuNavState {
                                menu_index: idx,
                                item_index: 0,
                            });
                            active_menu_anchor = Some(resp.rect);
                        }
                    }
                });
            });
        ui.separator();
    }

    // 2. Navigation & Action Toolbar
    let can_back = tab.history.can_go_back();
    let can_forward = tab.history.can_go_forward();
    let can_parent = tab
        .current_entry
        .as_ref()
        .is_some_and(|e| e.parent.exists());
    let can_prev = tab
        .current_entry
        .as_ref()
        .is_some_and(|e| e.previous.is_some());
    let can_next = tab.current_entry.as_ref().is_some_and(|e| e.next.is_some());
    let has_guide = tab.guide.is_some();
    let see_also_items = tab
        .current_entry
        .as_ref()
        .map(|e| e.see_also.clone())
        .unwrap_or_default();

    let mut see_also_anchor: Option<Rect> = None;
    let mut see_also_button_clicked = false;
    Frame::new()
        .inner_margin(Margin::symmetric(6, 3))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(can_back, egui::Button::new("←"))
                    .on_hover_text("Back (H / Alt+Left / Cmd+[)")
                    .clicked()
                    && tab.go_back()
                {
                    actions.push(AppAction::MarkDirty);
                }
                if ui
                    .add_enabled(can_forward, egui::Button::new("→"))
                    .on_hover_text("Forward (L / Alt+Right / Cmd+])")
                    .clicked()
                    && tab.go_forward()
                {
                    actions.push(AppAction::MarkDirty);
                }
                if ui
                    .add_enabled(can_parent, egui::Button::new("↑ Parent"))
                    .on_hover_text("Up to Parent Entry (Esc / Backspace / q)")
                    .clicked()
                    && tab.go_parent()
                {
                    actions.push(AppAction::MarkDirty);
                }
                ui.separator();
                if ui
                    .add_enabled(can_prev, egui::Button::new("« Prev"))
                    .on_hover_text("Previous Entry ([ / p / Ctrl+Left)")
                    .clicked()
                    && tab.go_previous()
                {
                    actions.push(AppAction::MarkDirty);
                }
                if ui
                    .add_enabled(can_next, egui::Button::new("Next »"))
                    .on_hover_text("Next Entry (] / Ctrl+Right)")
                    .clicked()
                    && tab.go_next()
                {
                    actions.push(AppAction::MarkDirty);
                }
                if ui
                    .add_enabled(has_guide, egui::Button::new("Home"))
                    .on_hover_text("First Entry in Guide (Cmd/Ctrl+Home)")
                    .clicked()
                    && tab.go_home()
                {
                    actions.push(AppAction::MarkDirty);
                }

                if !see_also_items.is_empty() {
                    ui.separator();
                    let is_open = tab.see_also_nav.is_some();
                    let resp = ui
                        .selectable_label(is_open, format!("See Also ({})", see_also_items.len()))
                        .on_hover_text("Related entries (press a)");
                    see_also_anchor = Some(resp.rect);
                    if resp.clicked() {
                        see_also_button_clicked = true;
                        tab.open_see_also();
                    }
                }

                ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                    if is_detached {
                        if ui
                            .button("Attach")
                            .on_hover_text("Dock this guide back into the main window")
                            .clicked()
                        {
                            actions.push(AppAction::AttachToMainWindow(tab.id));
                        }
                    } else if ui
                        .button("Detach")
                        .on_hover_text("Open this guide in its own OS window")
                        .clicked()
                    {
                        actions.push(AppAction::DetachToWindow(tab.id));
                    }

                    if let Some(credits) = tab.credits()
                        && ui
                            .button("Credits")
                            .on_hover_text("Show guide information and credits")
                            .clicked()
                    {
                        actions.push(AppAction::ShowCredits(credits));
                    }

                    if ui
                        .add_enabled(tab.current_entry.is_some(), egui::Button::new("Bookmark"))
                        .on_hover_text("Bookmark current entry (Cmd/Ctrl+D)")
                        .clicked()
                    {
                        actions.push(AppAction::PromptAddBookmark(tab.id));
                    }

                    if ui
                        .selectable_label(tab.find.open, "Find")
                        .on_hover_text("Find in current entry (Cmd/Ctrl+F)")
                        .clicked()
                    {
                        tab.find.open = !tab.find.open;
                        if tab.find.open {
                            tab.find.request_focus = true;
                        }
                        actions.push(AppAction::MarkDirty);
                    }
                });
            });
        });
    // Render keyboard-accessible Guide Menu popup or See Also popup (if open).
    if let Some(nav) = tab.menu_nav
        && let Some(menu) = guide_menus.get(nav.menu_index)
    {
        let anchor_pos = active_menu_anchor
            .map(|r| Pos2::new(r.left(), r.bottom() + 2.0))
            .unwrap_or_else(|| ui.min_rect().left_top() + Vec2::new(12.0, 28.0));
        let labels: Vec<String> = menu
            .items()
            .iter()
            .filter(|it| it.offset.is_some())
            .map(|it| it.text.clone())
            .collect();
        let outcome = show_keyboard_popup(
            ui.ctx(),
            ("guide_menu_popup", tab.id),
            anchor_pos,
            menu.title(),
            &labels,
            nav.item_index,
            menu_bar_clicked,
        );
        match outcome {
            PopupOutcome::None => {}
            PopupOutcome::Hovered(idx) => {
                if let Some(m) = &mut tab.menu_nav {
                    m.item_index = idx;
                }
            }
            PopupOutcome::Selected(idx) => {
                if tab.activate_guide_menu_item(Some(idx)) {
                    actions.push(AppAction::MarkDirty);
                }
            }
            PopupOutcome::Dismissed => {
                tab.menu_nav = None;
            }
        }
    } else if let Some(selected_idx) = tab.see_also_nav
        && !see_also_items.is_empty()
    {
        let anchor_pos = see_also_anchor
            .map(|r| Pos2::new(r.left(), r.bottom() + 2.0))
            .unwrap_or_else(|| ui.min_rect().left_top() + Vec2::new(12.0, 56.0));
        let labels: Vec<String> = see_also_items.iter().map(|it| it.text.clone()).collect();
        let outcome = show_keyboard_popup(
            ui.ctx(),
            ("see_also_popup", tab.id),
            anchor_pos,
            "See Also",
            &labels,
            selected_idx,
            see_also_button_clicked,
        );
        match outcome {
            PopupOutcome::None => {}
            PopupOutcome::Hovered(idx) => {
                tab.see_also_nav = Some(idx);
            }
            PopupOutcome::Selected(idx) => {
                if tab.activate_see_also_item(Some(idx)) {
                    actions.push(AppAction::MarkDirty);
                }
            }
            PopupOutcome::Dismissed => {
                tab.see_also_nav = None;
            }
        }
    }

    // 3. Inline In-Entry Find Bar
    if tab.find.open {
        ui.separator();
        show_inline_find_bar(ui, tab, config, actions);
    }

    ui.separator();

    // 4. Error Banner / Recovery View (e.g. if a restored file was moved or deleted)
    if let Some(err_msg) = tab.load_error.clone() {
        Frame::new().inner_margin(Margin::same(16)).show(ui, |ui| {
            ui.colored_label(ui.visuals().error_fg_color, RichText::new(err_msg).strong());
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button("Locate File...").clicked() {
                    actions.push(AppAction::LocateMissingGuide(tab.id));
                }
                if ui.button("Retry").clicked() {
                    actions.push(AppAction::RetryLoadGuide(tab.id));
                }
                if ui.button("Close").clicked() {
                    actions.push(AppAction::CloseInstance(tab.id));
                }
            });
        });
        return;
    }

    // 5. Pin Entry Status Bar at the bottom first so it always claims its exact height.
    egui::Panel::bottom(("guide_status_bar", tab.id))
        .frame(Frame::side_top_panel(ui.style()).inner_margin(Margin::symmetric(8, 4)))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                if let Some(entry) = &tab.current_entry {
                    ui.strong(entry.kind.label());
                    ui.separator();
                    ui.label(format!("{} lines", entry.lines.len()));
                    ui.separator();
                    ui.label(format!("Offset: 0x{:X}", entry.offset));
                    if let Some(line) = tab.selected_line {
                        ui.separator();
                        ui.label(format!("Line {}", line + 1));
                    }
                }
                ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                    let filename = tab
                        .path
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    ui.weak(filename)
                        .on_hover_text(tab.path.display().to_string());
                });
            });
        });

    // 6. Entry Canvas fills the exact remaining area above the status bar.
    let render_style = GuideRenderStyle {
        palette: &config.dos_palette,
        classic_roles: &config.classic_roles,
        modern_colours: config.modern_colours(ui.visuals().dark_mode),
        search_highlights: &config.search_highlight_colours,
        classic_dos: config.classic_dos_view,
        font_size: config.font_size,
    };

    let mut pending_nav: Option<u64> = None;

    egui::CentralPanel::default()
        .frame(
            Frame::new()
                .fill(render_style.canvas_background())
                .inner_margin(Margin::symmetric(10, 6)),
        )
        .show(ui, |ui| {
            let viewport_height = ui.available_height();
            let mut scroll_area = ScrollArea::both()
                .id_salt(("guide_entry_scroll", tab.id))
                .auto_shrink([false, false]);

            if let Some(restore) = tab.pending_scroll_restore.take() {
                scroll_area = scroll_area.scroll_offset(restore);
            }

            let scroll_output = scroll_area.show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;

                let Some(entry) = tab.current_entry.clone() else {
                    ui.label("No entry loaded.");
                    return;
                };

                let active_hl = tab
                    .find
                    .active_match
                    .and_then(|idx| tab.find.matches.get(idx))
                    .cloned();

                let min_row_width = ui.available_width();
                let mut selected_row_paint: Option<(Rect, std::sync::Arc<egui::Galley>)> = None;

                for (line_idx, line) in entry.lines.iter().enumerate() {
                    let is_selected = tab.selected_line == Some(line_idx);

                    // Collect highlights on this line if find bar is active.
                    let line_highlights: Vec<Range<usize>> = if tab.find.open {
                        tab.find
                            .matches
                            .iter()
                            .filter(|m| m.line_index == line_idx)
                            .map(|m| m.byte_range.clone())
                            .collect()
                    } else {
                        Vec::new()
                    };
                    let active_range = active_hl
                        .as_ref()
                        .filter(|m| m.line_index == line_idx)
                        .map(|m| &m.byte_range);

                    let job = build_line_layout_job(
                        &line.spans,
                        &render_style,
                        is_selected,
                        &line_highlights,
                        active_range,
                    );
                    let galley = ui.fonts_mut(|f| f.layout_job(job));
                    let row_size = Vec2::new(
                        galley.size().x.max(min_row_width),
                        galley.size().y.max(config.font_size + 2.0),
                    );
                    if line_idx == 0 && row_size.y > 0.0 {
                        tab.row_height = row_size.y;
                        tab.visible_rows = (viewport_height / row_size.y).floor().max(1.0) as usize;
                    }

                    let (rect, response) = ui.allocate_exact_size(row_size, Sense::click());

                    if is_selected {
                        match tab.scroll_target {
                            ScrollTarget::None => {}
                            ScrollTarget::Nearest => {
                                response.scroll_to_me(None);
                                tab.scroll_target = ScrollTarget::None;
                            }
                            ScrollTarget::Center => {
                                response.scroll_to_me(Some(egui::Align::Center));
                                tab.scroll_target = ScrollTarget::None;
                            }
                        }
                        selected_row_paint = Some((rect, galley));
                    } else {
                        if response.hovered() && line.link_offset.is_some() {
                            ui.painter().rect_filled(
                                rect,
                                0.0,
                                render_style.hovered_row_background(),
                            );
                        }
                        ui.painter()
                            .galley(rect.min, galley, render_style.default_fg());
                    }

                    if response.hovered() && line.link_offset.is_some() {
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    }

                    if response.clicked() {
                        tab.selected_line = Some(line_idx);
                        actions.push(AppAction::FocusInstance(tab.id));
                        if let Some(target_offset) = line.link_offset {
                            pending_nav = Some(target_offset as u64);
                        }
                        actions.push(AppAction::MarkDirty);
                    }

                    let guide_path = tab.path.clone();
                    let guide_title = tab.display_title();
                    let line_plain = line.plain.clone();
                    let link_offset = line.link_offset;
                    let entry_for_menu = entry.clone();
                    let credits_info = tab.credits();

                    response.context_menu(|ui| {
                        if let Some(target) = link_offset {
                            if ui.button("Open Link").clicked() {
                                pending_nav = Some(target as u64);
                                ui.close();
                            }
                            if ui.button("Open Link in New Tab").clicked() {
                                actions.push(AppAction::OpenGuide {
                                    path: guide_path.clone(),
                                    offset: Some(target as u64),
                                    line: None,
                                    force_new_tab: true,
                                });
                                ui.close();
                            }
                            if ui.button("Open Link in New Window").clicked() {
                                actions.push(AppAction::OpenGuideInNewWindow {
                                    path: guide_path.clone(),
                                    offset: Some(target as u64),
                                    line: None,
                                });
                                ui.close();
                            }
                            ui.separator();
                        }

                        if ui.button("Copy This Line").clicked() {
                            actions.push(AppAction::CopyToClipboard {
                                text: line_plain.clone(),
                                label: "Copied line to clipboard".into(),
                            });
                            ui.close();
                        }
                        if ui.button("Copy Entry (Plain Text)").clicked() {
                            actions.push(AppAction::CopyToClipboard {
                                text: entry_for_menu.plain_text(),
                                label: "Copied entry text to clipboard".into(),
                            });
                            ui.close();
                        }
                        if ui.button("Copy Entry (NG Source)").clicked() {
                            actions.push(AppAction::CopyToClipboard {
                                text: entry_for_menu.source_text(),
                                label: "Copied NG source to clipboard".into(),
                            });
                            ui.close();
                        }
                        ui.separator();
                        if ui.button("Save Entry as Plain Text...").clicked() {
                            actions.push(AppAction::SaveEntryToFile {
                                suggested_name: format!("{}.txt", sanitize_filename(&guide_title)),
                                content: entry_for_menu.plain_text(),
                                is_source: false,
                            });
                            ui.close();
                        }
                        if ui.button("Save Entry as NG Source...").clicked() {
                            actions.push(AppAction::SaveEntryToFile {
                                suggested_name: format!("{}.ngo", sanitize_filename(&guide_title)),
                                content: entry_for_menu.source_text(),
                                is_source: true,
                            });
                            ui.close();
                        }
                        ui.separator();
                        if ui.button("Bookmark This Entry...").clicked() {
                            tab.selected_line = Some(line_idx);
                            actions.push(AppAction::PromptAddBookmark(tab.id));
                            ui.close();
                        }
                        if !entry_for_menu.see_also.is_empty() {
                            ui.menu_button("See Also", |ui| {
                                for sa in &entry_for_menu.see_also {
                                    if let Some(offset) = sa.offset
                                        && ui.button(&sa.text).clicked()
                                    {
                                        pending_nav = Some(offset as u64);
                                        ui.close();
                                    }
                                }
                            });
                        }
                        if let Some(credits) = credits_info {
                            ui.separator();
                            if ui.button("Guide Credits...").clicked() {
                                actions.push(AppAction::ShowCredits(credits));
                                ui.close();
                            }
                        }
                    });
                }

                // Paint the selected row on top so no neighboring row's attribute
                // background or pixel-rounding can ever notch its highlight bar.
                if let Some((rect, galley)) = selected_row_paint {
                    ui.painter()
                        .rect_filled(rect, 0.0, render_style.selected_row_background());
                    ui.painter()
                        .galley(rect.min, galley, render_style.default_fg());
                }
            });

            let new_offset = scroll_output.state.clamped_offset();
            if (new_offset - tab.scroll_offset).length_sq() > 1.0 {
                tab.scroll_offset = new_offset;
            }
        });

    if let Some(offset) = pending_nav {
        tab.navigate_to(offset, None, true);
        actions.push(AppAction::MarkDirty);
    }
}

fn show_inline_find_bar(
    ui: &mut Ui,
    tab: &mut GuideTabState,
    config: &AppConfig,
    actions: &mut Vec<AppAction>,
) {
    let mut changed = false;
    let mut do_next = false;
    let mut do_prev = false;
    let mut close_bar = false;

    Frame::new()
        .inner_margin(Margin::symmetric(8, 4))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label("Find in entry:");
                let resp = ui.add(
                    egui::TextEdit::singleline(&mut tab.find.query)
                        .desired_width(200.0)
                        .hint_text("Search current entry..."),
                );
                paint_text_edit_focus_ring(ui, &resp);
                if tab.find.request_focus {
                    resp.request_focus();
                    let char_len = tab.find.query.chars().count();
                    if let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), resp.id) {
                        state.cursor.set_char_range(Some(CCursorRange::two(
                            CCursor::new(0),
                            CCursor::new(char_len),
                        )));
                        state.store(ui.ctx(), resp.id);
                    }
                    tab.find.request_focus = false;
                }
                if resp.changed() {
                    changed = true;
                }
                if resp.has_focus() {
                    if ui.input(|i| i.key_pressed(Key::Enter)) {
                        if ui.input(|i| i.modifiers.shift) {
                            do_prev = true;
                        } else {
                            // `vim`/`less`-style: Enter returns focus to the entry viewer
                            // while keeping the Find bar open so `n`/`N`/`j`/`k` work immediately.
                            resp.surrender_focus();
                        }
                    }
                    if ui.input(|i| i.key_pressed(Key::Escape)) {
                        resp.surrender_focus();
                        close_bar = true;
                    }
                }

                if ui.button("↑").on_hover_text("Previous match").clicked() {
                    do_prev = true;
                }
                if ui.button("↓").on_hover_text("Next match").clicked() {
                    do_next = true;
                }

                if ui.checkbox(&mut tab.find.case_sensitive, "Case").changed() {
                    changed = true;
                }
                if ui.checkbox(&mut tab.find.use_regex, "Regex").changed() {
                    changed = true;
                }

                if let Some(err) = &tab.find.error {
                    ui.colored_label(ui.visuals().error_fg_color, err);
                } else if !tab.find.query.is_empty() {
                    let status = if tab.find.matches.is_empty() {
                        "No matches".to_string()
                    } else {
                        let idx = tab.find.active_match.map(|i| i + 1).unwrap_or(0);
                        format!("{idx} / {}", tab.find.matches.len())
                    };
                    ui.weak(status);
                }

                ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .button("×")
                        .on_hover_text("Close find bar (Esc)")
                        .clicked()
                    {
                        close_bar = true;
                    }
                });
            });
        });

    if changed {
        tab.recompute_find_matches(config.short_entry_prefer_bol);
        actions.push(AppAction::MarkDirty);
    }
    if do_next {
        tab.find_next(config.short_entry_prefer_bol);
    }
    if do_prev {
        tab.find_prev(config.short_entry_prefer_bol);
    }
    if close_bar {
        tab.find.open = false;
        actions.push(AppAction::MarkDirty);
    }
}

enum PopupOutcome {
    None,
    Hovered(usize),
    Selected(usize),
    Dismissed,
}

fn show_keyboard_popup(
    ctx: &egui::Context,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    anchor: Pos2,
    header: &str,
    items: &[String],
    selected_idx: usize,
    opened_by_click_this_frame: bool,
) -> PopupOutcome {
    let mut outcome = PopupOutcome::None;
    let area_resp = egui::Area::new(egui::Id::unique(id_salt))
        .order(Order::Foreground)
        .fixed_pos(anchor)
        .constrain(true)
        .show(ctx, |ui| {
            Frame::popup(ui.style())
                .inner_margin(Margin::same(6))
                .show(ui, |ui| {
                    ui.set_min_width(220.0);
                    ui.set_max_width(420.0);
                    ui.horizontal(|ui| {
                        ui.strong(header);
                        ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.weak("↑↓/jk • Enter • Esc");
                        });
                    });
                    ui.separator();

                    ui.with_layout(Layout::top_down_justified(egui::Align::LEFT), |ui| {
                        for (idx, label) in items.iter().enumerate() {
                            let is_selected = idx == selected_idx;
                            let display = if idx < 9 {
                                format!("{}. {label}", idx + 1)
                            } else {
                                format!("   {label}")
                            };
                            let resp =
                                ui.add(egui::Button::selectable(is_selected, display).truncate());
                            if resp.clicked() {
                                outcome = PopupOutcome::Selected(idx);
                            } else if resp.hovered()
                                && !is_selected
                                && matches!(outcome, PopupOutcome::None)
                            {
                                outcome = PopupOutcome::Hovered(idx);
                            }
                        }
                    });
                });
        });

    // Clicking outside the popup dismisses it (skip on the exact click that opened it).
    if matches!(outcome, PopupOutcome::None)
        && !opened_by_click_this_frame
        && ctx.input(|i| i.pointer.any_pressed())
        && let Some(pos) = ctx.input(|i| i.pointer.interact_pos())
        && !area_resp.response.rect.contains(pos)
    {
        outcome = PopupOutcome::Dismissed;
    }

    outcome
}

fn sanitize_filename(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.is_empty() {
        "entry".to_string()
    } else {
        cleaned
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::guide_engine::EntryLine;
    use norton_guide::entry::parent::EntryParent;

    fn sample_tab_with_lines(count: usize, visible_rows: usize) -> GuideTabState {
        let lines = (0..count)
            .map(|i| EntryLine::new(format!("Line {i}"), None))
            .collect();
        GuideTabState {
            id: GuideInstanceId(1),
            path: PathBuf::from("test.ng"),
            guide: None,
            load_error: None,
            current_entry: Some(LoadedEntry {
                offset: 0,
                kind: EntryKind::Long,
                previous: None,
                next: None,
                parent: EntryParent::default(),
                lines,
                see_also: Vec::new(),
            }),
            selected_line: Some(0),
            scroll_offset: Vec2::ZERO,
            pending_scroll_restore: None,
            scroll_target: ScrollTarget::None,
            visible_rows,
            row_height: 18.0,
            history: NavHistory::new(),
            find: InEntryFindState::default(),
            menu_nav: None,
            see_also_nav: None,
            last_matched_offset: None,
        }
    }

    #[test]
    fn half_page_horizontal_scroll_and_see_also_navigation() {
        let mut tab = sample_tab_with_lines(40, 12);
        tab.half_page_down();
        assert_eq!(tab.selected_line, Some(6));
        tab.half_page_up();
        assert_eq!(tab.selected_line, Some(0));

        tab.scroll_horizontal(80.0);
        assert_eq!(tab.scroll_offset.x, 80.0);
        tab.scroll_horizontal(-200.0);
        assert_eq!(tab.scroll_offset.x, 0.0);
        tab.scroll_horizontal(50.0);
        tab.scroll_to_left_edge();
        assert_eq!(tab.scroll_offset.x, 0.0);

        // No See Also items yet -> open_see_also does nothing.
        tab.open_see_also();
        assert!(tab.see_also_nav.is_none());

        // Populate See Also items and verify wrap-around movement.
        tab.current_entry.as_mut().unwrap().see_also.extend([
            Link::new("First", Some(100)),
            Link::new("Second", Some(200)),
        ]);
        tab.open_see_also();
        assert_eq!(tab.see_also_nav, Some(0));
        tab.move_see_also_item(-1);
        assert_eq!(tab.see_also_nav, Some(1));
        tab.move_see_also_item(1);
        assert_eq!(tab.see_also_nav, Some(0));
        tab.close_popups();
        assert!(!tab.has_open_popup());
    }

    #[test]
    fn home_end_page_up_and_page_down_clamp_and_step_by_visible_rows() {
        let mut tab = sample_tab_with_lines(50, 10);

        tab.page_down();
        assert_eq!(tab.selected_line, Some(9)); // step = visible_rows - 1
        assert_eq!(tab.scroll_target, ScrollTarget::Nearest);

        tab.page_down();
        assert_eq!(tab.selected_line, Some(18));

        tab.select_last_line();
        assert_eq!(tab.selected_line, Some(49));

        tab.page_down();
        assert_eq!(tab.selected_line, Some(49)); // clamped at end

        tab.page_up();
        assert_eq!(tab.selected_line, Some(40));

        tab.select_first_line();
        assert_eq!(tab.selected_line, Some(0));
        assert_eq!(tab.pending_scroll_restore, Some(Vec2::ZERO));

        tab.page_up();
        assert_eq!(tab.selected_line, Some(0)); // clamped at start
    }

    #[test]
    fn keyboard_popup_fits_all_items_and_resizes_across_menus() {
        let ctx = egui::Context::default();
        let popup_id = egui::Id::unique(("guide_menu_popup", GuideInstanceId(1)));
        let anchor = Pos2::new(16.0, 28.0);
        let input = || egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1024.0, 900.0))),
            ..Default::default()
        };

        let render_popup = |header: &str, items: &[String]| -> Rect {
            // Run two frames so egui::Area settles its measured content size.
            for _ in 0..2 {
                let mut output = ctx.run_ui(input(), |ui| {
                    show_keyboard_popup(
                        ui.ctx(),
                        ("guide_menu_popup", GuideInstanceId(1)),
                        anchor,
                        header,
                        items,
                        0,
                        false,
                    );
                });
                output.textures_delta.clear();
            }
            ctx.memory(|m| m.area_rect(popup_id))
                .expect("popup area rect should be recorded")
        };

        let short_items: Vec<String> = (1..=3).map(|i| format!("Item {i}")).collect();
        let tall_items: Vec<String> = (1..=20)
            .map(|i| format!("Menu Option Number {i}"))
            .collect();

        let short_rect = render_popup("Short", &short_items);
        let tall_rect = render_popup("Tall", &tall_items);
        let shrunk_rect = render_popup("Short", &short_items);

        // Tall menu with 20 items must expand past the old 320px scroll cap rather than scrolling.
        assert!(
            tall_rect.height() > 360.0,
            "expected 20-item popup to expand past 320px without scrolling, got {:?}",
            tall_rect
        );
        // Switching back to a 3-item menu must shrink back to fit its content.
        assert!(
            (shrunk_rect.height() - short_rect.height()).abs() < 1.0,
            "expected popup height to shrink back from {:?} to {:?}, got {:?}",
            tall_rect,
            short_rect,
            shrunk_rect
        );
    }
}
