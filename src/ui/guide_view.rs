//! Shared Norton Guide viewer rendered identically inside main-window tabs
//! and detached native OS windows.

use std::ops::Range;
use std::path::PathBuf;

use egui::{
    Color32, CursorIcon, Frame, Key, Layout, Margin, MenuBar, RichText, ScrollArea, Sense, Ui, Vec2,
};

use crate::guide_engine::{EntryKind, GuideHandle, LoadedEntry, NavHistory, NavPoint};
use crate::render::{GuideRenderStyle, build_line_layout_job};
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

/// Complete runtime state for one open Norton Guide tab or detached OS window.
pub struct GuideTabState {
    pub id: GuideInstanceId,
    pub path: PathBuf,
    pub handle: Option<GuideHandle>,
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
            handle: None,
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
            handle: None,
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
        match GuideHandle::open(&self.path) {
            Ok(mut handle) => {
                let entry_res = match offset {
                    Some(off) => handle
                        .load_entry_at(off)
                        .or_else(|_| handle.load_first_entry()),
                    None => handle.load_first_entry(),
                };
                match entry_res {
                    Ok(entry) => {
                        let clamped_line = line.filter(|&l| l < entry.lines.len()).or_else(|| {
                            if entry.kind == EntryKind::Short && !entry.lines.is_empty() {
                                Some(0)
                            } else {
                                None
                            }
                        });
                        self.current_entry = Some(entry);
                        self.selected_line = clamped_line;
                        self.handle = Some(handle);
                        self.last_matched_offset = None;
                    }
                    Err(err) => {
                        self.handle = Some(handle);
                        self.current_entry = None;
                        self.load_error = Some(format!("Failed to load entry: {err}"));
                    }
                }
            }
            Err(err) => {
                self.handle = None;
                self.current_entry = None;
                self.load_error = Some(format!("Could not open {}: {err}", self.path.display()));
            }
        }
    }

    /// Display title for tabs and OS window titles.
    pub fn display_title(&self) -> String {
        if let Some(handle) = &self.handle {
            handle.metadata().display_title()
        } else {
            self.path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "Guide".to_string())
        }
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

        let Some(handle) = self.handle.as_mut() else {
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

        match handle.load_entry_at(target_offset) {
            Ok(entry) => {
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
        let Some(first) = self
            .handle
            .as_ref()
            .map(|h| h.metadata().first_entry_offset)
        else {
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

    /// Move down by one viewport page (`PageDown`).
    pub fn page_down(&mut self) {
        self.move_selection(self.page_step());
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

    // 1. Guide-specific Norton Guide menu bar (from the `.ng` file's menus)
    let mut menu_jump: Option<u64> = None;
    if let Some(handle) = &tab.handle
        && !handle.metadata().menus.is_empty()
    {
        Frame::new()
            .inner_margin(Margin::symmetric(6, 2))
            .show(ui, |ui| {
                MenuBar::new().ui(ui, |ui| {
                    for menu in &handle.metadata().menus {
                        ui.menu_button(&menu.title, |ui| {
                            for item in &menu.items {
                                if ui.button(&item.prompt).clicked() {
                                    menu_jump = Some(item.offset as u64);
                                    ui.close();
                                }
                            }
                        });
                    }
                });
            });
        ui.separator();
    }
    if let Some(offset) = menu_jump {
        tab.navigate_to(offset, None, true);
        actions.push(AppAction::MarkDirty);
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
    let has_handle = tab.handle.is_some();
    let see_also_items = tab
        .current_entry
        .as_ref()
        .map(|e| e.see_also.clone())
        .unwrap_or_default();

    let mut see_also_jump: Option<u64> = None;
    Frame::new()
        .inner_margin(Margin::symmetric(6, 3))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(can_back, egui::Button::new("←"))
                    .on_hover_text("Back (Alt+Left / Cmd+[)")
                    .clicked()
                    && tab.go_back()
                {
                    actions.push(AppAction::MarkDirty);
                }
                if ui
                    .add_enabled(can_forward, egui::Button::new("→"))
                    .on_hover_text("Forward (Alt+Right / Cmd+])")
                    .clicked()
                    && tab.go_forward()
                {
                    actions.push(AppAction::MarkDirty);
                }
                if ui
                    .add_enabled(can_parent, egui::Button::new("↑ Parent"))
                    .on_hover_text("Up to Parent Entry (Esc / Backspace)")
                    .clicked()
                    && tab.go_parent()
                {
                    actions.push(AppAction::MarkDirty);
                }
                ui.separator();
                if ui
                    .add_enabled(can_prev, egui::Button::new("« Prev"))
                    .on_hover_text("Previous Entry ([)")
                    .clicked()
                    && tab.go_previous()
                {
                    actions.push(AppAction::MarkDirty);
                }
                if ui
                    .add_enabled(can_next, egui::Button::new("Next »"))
                    .on_hover_text("Next Entry (])")
                    .clicked()
                    && tab.go_next()
                {
                    actions.push(AppAction::MarkDirty);
                }
                if ui
                    .add_enabled(has_handle, egui::Button::new("Home"))
                    .on_hover_text("First Entry in Guide")
                    .clicked()
                    && tab.go_home()
                {
                    actions.push(AppAction::MarkDirty);
                }

                if !see_also_items.is_empty() {
                    ui.separator();
                    ui.menu_button(format!("See Also ({})", see_also_items.len()), |ui| {
                        for item in &see_also_items {
                            if ui.button(&item.prompt).clicked() {
                                see_also_jump = Some(item.offset as u64);
                                ui.close();
                            }
                        }
                    });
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

                    if let Some(handle) = &tab.handle
                        && ui
                            .button("Credits")
                            .on_hover_text("Show guide information and credits")
                            .clicked()
                    {
                        actions.push(AppAction::ShowCredits(handle.metadata().clone()));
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
    if let Some(offset) = see_also_jump {
        tab.navigate_to(offset, None, true);
        actions.push(AppAction::MarkDirty);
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
            ui.colored_label(
                Color32::from_rgb(230, 90, 90),
                RichText::new(err_msg).strong(),
            );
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
        classic_dos: config.classic_dos_view,
        dark_mode: ui.visuals().dark_mode,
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
                        ui.painter()
                            .rect_filled(rect, 0.0, render_style.selected_row_background());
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
                    } else if response.hovered() && line.link_offset.is_some() {
                        ui.painter()
                            .rect_filled(rect, 0.0, render_style.hovered_row_background());
                    }

                    if response.hovered() && line.link_offset.is_some() {
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    }

                    ui.painter()
                        .galley(rect.min, galley, render_style.default_fg());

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
                    let credits_meta = tab.handle.as_ref().map(|h| h.metadata().clone());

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
                                    if ui.button(&sa.prompt).clicked() {
                                        pending_nav = Some(sa.offset as u64);
                                        ui.close();
                                    }
                                }
                            });
                        }
                        if let Some(meta) = credits_meta {
                            ui.separator();
                            if ui.button("Guide Credits...").clicked() {
                                actions.push(AppAction::ShowCredits(meta));
                                ui.close();
                            }
                        }
                    });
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
                if tab.find.request_focus {
                    resp.request_focus();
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
                            do_next = true;
                        }
                    }
                    if ui.input(|i| i.key_pressed(Key::Escape)) {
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
                    ui.colored_label(Color32::from_rgb(230, 90, 90), err);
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
            handle: None,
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
            last_matched_offset: None,
        }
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
}
