//! Top-level `eframe::App` state and orchestration for `guides`.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

#[cfg(not(target_os = "macos"))]
use egui::{
    CentralPanel, Context, Key, Layout, MenuBar, RichText, ThemePreference, Ui, ViewportBuilder,
    ViewportCommand, ViewportId,
};
#[cfg(target_os = "macos")]
use egui::{
    CentralPanel, Context, RichText, ThemePreference, Ui, ViewportBuilder, ViewportCommand,
    ViewportId,
};
use egui_dock::{DockArea, DockState, NodePath, Style as DockStyle};

use norton_guide::Header;

use crate::guide_engine::GuideCredits;
use crate::render::{FontCatalog, ThemeMode, apply_guide_font, apply_platform_style};
use crate::search::{SearchEvent, SearchManager, SearchRequest, SearchScope};
#[cfg(not(target_os = "macos"))]
use crate::storage::SidebarSide;
use crate::storage::{
    AppConfig, BookmarkStore, DetachedWindowSnapshot, GuideDirectory, GuideInstanceId,
    SavedDockNode, SessionState, StoragePaths, WindowRect, read_json_or_default, write_json_atomic,
};
use crate::ui::dialogs::{BookmarkDialogMode, DialogState, show_dialogs};
use crate::ui::dock::GuideTabViewer;
use crate::ui::guide_view::{GuideTabState, show_guide_view};
#[cfg(target_os = "macos")]
use crate::ui::macos_menu::{MacMenuBar, MacMenuCommand, MenuStateSnapshot};
#[cfg(target_os = "macos")]
use crate::ui::macos_open_files;
use crate::ui::search_panel::{GlobalSearchPanelState, show_search_panel};
use crate::ui::shortcuts::{handle_global_shortcuts, handle_guide_shortcuts};
use crate::ui::sidebar::show_sidebar;
use crate::ui::{AppAction, reveal_in_file_manager};

/// Runtime descriptor for a detached native OS window hosting a single guide instance.
struct DetachedWindow {
    instance_id: GuideInstanceId,
    viewport_id: ViewportId,
    /// Immutable initial geometry passed to `ViewportBuilder` (never updated while open,
    /// so `ViewportBuilder` never fights user moves or resizes).
    initial_rect: Option<WindowRect>,
    /// Live geometry (`outer_rect.min` position + `inner_rect.size()` dimensions) saved to `session.json`.
    saved_rect: Option<WindowRect>,
}

/// Brief status message shown in the bottom-right corner of the menu bar / status strip.
struct StatusToast {
    message: String,
    expires_at: Instant,
}

/// Main `guides` application implementing `eframe::App`.
pub struct GuidesApp {
    paths: StoragePaths,
    config: AppConfig,
    directory: GuideDirectory,
    bookmarks: BookmarkStore,

    next_instance_id: u64,
    dock_state: DockState<GuideInstanceId>,
    instances: HashMap<GuideInstanceId, GuideTabState>,
    detached_windows: Vec<DetachedWindow>,
    last_focused_instance: Option<GuideInstanceId>,

    search_panel: GlobalSearchPanelState,
    search_manager: SearchManager,
    dialogs: DialogState,
    font_catalog: FontCatalog,
    #[cfg(target_os = "macos")]
    mac_menu: MacMenuBar,

    toast: Option<StatusToast>,
    dirty: bool,
    last_save: Instant,
}

impl GuidesApp {
    /// Construct and restore the application from disk, plus open any CLI-passed `.ng` paths.
    pub fn new(cc: &eframe::CreationContext<'_>, initial_files: Vec<PathBuf>) -> Self {
        let paths = StoragePaths::resolve();
        let config: AppConfig = read_json_or_default(&paths.config_file());
        let mut directory: GuideDirectory = read_json_or_default(&paths.directory_file());
        directory.apply_sort();
        let bookmarks: BookmarkStore = read_json_or_default(&paths.bookmarks_file());
        let session: SessionState = read_json_or_default(&paths.session_file());

        let font_catalog = FontCatalog::load_system();
        apply_guide_font(
            &cc.egui_ctx,
            &font_catalog,
            &config.font_family,
            config.use_system_ui_font,
        );
        apply_platform_style(&cc.egui_ctx);
        apply_theme(&cc.egui_ctx, config.theme);

        // Restore live GuideTabState instances from saved snapshots.
        let mut instances = HashMap::new();
        for (id, snap) in session.instances {
            instances.insert(id, GuideTabState::from_snapshot(id, snap));
        }

        // Rebuild DockState and prune any dangling tab references.
        let mut dock_state = session.dock_layout.into_dock_state();
        dock_state.translations.tab_context_menu.close_button = "Close Tab".to_string();
        let valid_ids: HashSet<GuideInstanceId> = instances.keys().copied().collect();
        dock_state.retain_tabs(|id| valid_ids.contains(id));

        let mut detached_windows = Vec::new();
        for dw in session.detached_windows {
            if instances.contains_key(&dw.instance_id) {
                detached_windows.push(DetachedWindow {
                    instance_id: dw.instance_id,
                    viewport_id: viewport_id_for(dw.instance_id),
                    initial_rect: dw.rect,
                    saved_rect: dw.rect,
                });
            }
        }

        let next_instance_id = session
            .next_instance_id
            .max(instances.keys().map(|id| id.0 + 1).max().unwrap_or(1));

        let search_panel = GlobalSearchPanelState::from_snapshot(session.global_search);
        #[cfg(target_os = "macos")]
        let mac_menu = MacMenuBar::new(&cc.egui_ctx);

        let mut app = Self {
            paths,
            config,
            directory,
            bookmarks,
            next_instance_id,
            dock_state,
            instances,
            detached_windows,
            last_focused_instance: session.last_focused_instance,
            search_panel,
            search_manager: SearchManager::new(),
            dialogs: DialogState::default(),
            font_catalog,
            #[cfg(target_os = "macos")]
            mac_menu,
            toast: None,
            dirty: false,
            last_save: Instant::now(),
        };

        for path in initial_files {
            app.open_guide(path, None, None, false);
        }

        #[cfg(target_os = "macos")]
        {
            crate::render::platform_style::install_system_colors_observer(&cc.egui_ctx);
            macos_open_files::attach_repaint_context(&cc.egui_ctx);
            for path in macos_open_files::take_pending_open_files() {
                app.open_guide(path, None, None, false);
            }
            app.sync_mac_menu();
        }

        app
    }

    fn alloc_instance_id(&mut self) -> GuideInstanceId {
        let id = GuideInstanceId(self.next_instance_id);
        self.next_instance_id = self.next_instance_id.saturating_add(1);
        id
    }

    fn show_toast(&mut self, msg: impl Into<String>) {
        self.toast = Some(StatusToast {
            message: msg.into(),
            expires_at: Instant::now() + Duration::from_secs(4),
        });
    }

    /// Return the currently focused guide instance (checking active dock tab as fallback).
    fn active_instance_id(&mut self) -> Option<GuideInstanceId> {
        if let Some(id) = self.last_focused_instance
            && self.instances.contains_key(&id)
        {
            return Some(id);
        }
        if let Some((_, &mut id)) = self.dock_state.find_active_focused()
            && self.instances.contains_key(&id)
        {
            return Some(id);
        }
        self.dock_state
            .iter_all_tabs()
            .next()
            .map(|(_, &id)| id)
            .or_else(|| self.detached_windows.first().map(|w| w.instance_id))
    }

    /// Open a guide in the dock (reusing an existing docked tab for the same file unless `force_new_tab`).
    fn open_guide(
        &mut self,
        path: PathBuf,
        offset: Option<u64>,
        line: Option<usize>,
        force_new_tab: bool,
    ) {
        if !force_new_tab {
            // Check if this guide is already open in a docked tab.
            let existing_tab = self.dock_state.iter_all_tabs().find_map(|(tab_path, &id)| {
                self.instances
                    .get(&id)
                    .filter(|state| paths_match(&state.path, &path))
                    .map(|_| (tab_path, id))
            });

            if let Some((tab_path, id)) = existing_tab {
                let _ = self.dock_state.set_active_tab(tab_path);
                self.dock_state.set_focused_node_and_surface(NodePath {
                    surface: tab_path.surface,
                    node: tab_path.node,
                });
                if let Some(state) = self.instances.get_mut(&id)
                    && let Some(off) = offset
                {
                    state.navigate_to(off, line, true);
                }
                self.last_focused_instance = Some(id);
                self.dirty = true;
                return;
            }
        }

        let id = self.alloc_instance_id();
        let tab = GuideTabState::open(id, path, offset, line);
        self.instances.insert(id, tab);
        self.dock_state.push_to_focused_leaf(id);
        if let Some(tab_path) = self.dock_state.find_tab_from(|&t| t == id) {
            let _ = self.dock_state.set_active_tab(tab_path);
            self.dock_state.set_focused_node_and_surface(NodePath {
                surface: tab_path.surface,
                node: tab_path.node,
            });
        }
        self.last_focused_instance = Some(id);
        self.dirty = true;
    }

    /// Open a guide directly into a new detached OS window.
    fn open_guide_in_new_window(
        &mut self,
        path: PathBuf,
        offset: Option<u64>,
        line: Option<usize>,
    ) {
        let id = self.alloc_instance_id();
        let tab = GuideTabState::open(id, path, offset, line);
        self.instances.insert(id, tab);
        self.detached_windows.push(DetachedWindow {
            instance_id: id,
            viewport_id: viewport_id_for(id),
            initial_rect: None,
            saved_rect: None,
        });
        self.last_focused_instance = Some(id);
        self.dirty = true;
    }

    /// Detach a docked tab into its own native OS window.
    fn detach_to_window(&mut self, id: GuideInstanceId) {
        if let Some(tab_path) = self.dock_state.find_tab_from(|&t| t == id) {
            self.dock_state.remove_tab(tab_path);
        }
        if !self.detached_windows.iter().any(|w| w.instance_id == id)
            && self.instances.contains_key(&id)
        {
            self.detached_windows.push(DetachedWindow {
                instance_id: id,
                viewport_id: viewport_id_for(id),
                initial_rect: None,
                saved_rect: None,
            });
            self.last_focused_instance = Some(id);
            self.dirty = true;
        }
    }

    /// Re-attach a detached OS window back into the main window's dock.
    fn attach_to_main_window(&mut self, id: GuideInstanceId) {
        self.detached_windows.retain(|w| w.instance_id != id);
        if self.instances.contains_key(&id) && self.dock_state.find_tab_from(|&t| t == id).is_none()
        {
            self.dock_state.push_to_focused_leaf(id);
            if let Some(tab_path) = self.dock_state.find_tab_from(|&t| t == id) {
                let _ = self.dock_state.set_active_tab(tab_path);
                self.dock_state.set_focused_node_and_surface(NodePath {
                    surface: tab_path.surface,
                    node: tab_path.node,
                });
            }
            self.last_focused_instance = Some(id);
            self.dirty = true;
        }
    }

    /// Cycle the active tab forward or backward within the focused dock leaf.
    fn cycle_focused_pane_tab(&mut self, forward: bool) {
        let leaf_path = self
            .dock_state
            .focused_leaf()
            .or_else(|| self.dock_state.iter_leaves().next().map(|(path, _)| path));
        let Some(path) = leaf_path else {
            return;
        };
        if let Ok(leaf) = self.dock_state.leaf_mut(path) {
            let count = leaf.tabs.len();
            if count <= 1 {
                return;
            }
            let current = leaf.active.0.min(count - 1);
            let next = if forward {
                (current + 1) % count
            } else {
                (current + count - 1) % count
            };
            leaf.active = egui_dock::TabIndex(next);
            self.last_focused_instance = Some(leaf.tabs[next]);
            self.dirty = true;
        }
    }

    /// Close a guide tab or detached OS window and free its open `NortonGuide`.
    fn close_instance(&mut self, id: GuideInstanceId) {
        if let Some(tab_path) = self.dock_state.find_tab_from(|&t| t == id) {
            self.dock_state.remove_tab(tab_path);
        }
        self.detached_windows.retain(|w| w.instance_id != id);
        self.instances.remove(&id);
        if self.last_focused_instance == Some(id) {
            self.last_focused_instance = None;
        }
        self.dirty = true;
    }

    /// Return the active docked tab ID when there is at least one other docked tab to close.
    fn close_other_tabs_target(&mut self) -> Option<GuideInstanceId> {
        let id = self.active_instance_id()?;
        let is_docked = self.dock_state.find_tab_from(|&t| t == id).is_some();
        let docked_count = self.dock_state.iter_all_tabs().count();
        (is_docked && docked_count > 1).then_some(id)
    }

    /// Close all docked tabs in the main window except `keep_id`, leaving detached windows open.
    fn close_other_tabs(&mut self, keep_id: GuideInstanceId) {
        if close_other_docked_tabs(&mut self.dock_state, &mut self.instances, keep_id) {
            self.last_focused_instance = Some(keep_id);
            self.dirty = true;
        }
    }

    /// Poll background search worker events and update the search panel state.
    fn poll_search_events(&mut self) {
        let events = self.search_manager.poll();
        for ev in events {
            match ev {
                SearchEvent::Progress {
                    guides_done,
                    guides_total,
                    entries_scanned,
                    current_guide,
                    ..
                } => {
                    self.search_panel.progress_fraction = if guides_total > 0 {
                        guides_done as f32 / guides_total as f32
                    } else {
                        0.0
                    };
                    self.search_panel.current_guide_label = current_guide;
                    self.search_panel.status = format!(
                        "{} hits ({} entries scanned, {}/{} guides)",
                        self.search_panel.hits.len(),
                        entries_scanned,
                        guides_done + 1,
                        guides_total
                    );
                }
                SearchEvent::HitBatch { hits, .. } => {
                    self.search_panel.hits.extend(hits);
                }
                SearchEvent::GuideError {
                    guide_title,
                    message,
                    ..
                } => {
                    self.show_toast(format!("Search skipped {guide_title}: {message}"));
                }
                SearchEvent::Finished {
                    elapsed_ms,
                    entries_scanned,
                    total_hits,
                    cancelled,
                    ..
                } => {
                    self.search_panel.progress_fraction = 1.0;
                    self.search_panel.current_guide_label.clear();
                    self.search_panel.status = if cancelled {
                        format!(
                            "Stopped — {total_hits} hits in {entries_scanned} entries ({elapsed_ms} ms)"
                        )
                    } else {
                        format!(
                            "Found {total_hits} hits across {entries_scanned} entries ({elapsed_ms} ms)"
                        )
                    };
                    self.dirty = true;
                }
            }
        }
    }

    /// Launch a non-blocking background search based on current panel & config settings.
    fn start_global_search(&mut self, ctx: &Context) {
        self.search_panel.error = None;
        self.search_panel.hits.clear();
        self.search_panel.progress_fraction = 0.0;
        self.search_panel.current_guide_label.clear();

        let scope = if self.config.search_all_guides {
            if self.directory.guides.is_empty() {
                self.search_panel.error = Some("Guide Directory is empty.".into());
                return;
            }
            SearchScope::Directory(self.directory.guides.clone())
        } else {
            let Some(active_id) = self.active_instance_id() else {
                self.search_panel.error = Some("No guide is currently open.".into());
                return;
            };
            let Some(state) = self.instances.get(&active_id) else {
                self.search_panel.error = Some("No guide is currently open.".into());
                return;
            };
            SearchScope::CurrentGuide {
                title: state.display_title(),
                path: state.path.clone(),
            }
        };

        let req = SearchRequest {
            query: self.search_panel.query.clone(),
            scope,
            case_sensitive: self.config.search_case_sensitive,
            use_regex: self.config.search_use_regex,
            include_short: self.config.search_include_short,
            include_long: self.config.search_include_long,
        };

        let repaint_ctx = ctx.clone();
        match self
            .search_manager
            .start(req, move || repaint_ctx.request_repaint())
        {
            Ok(_) => {
                self.search_panel.status = "Searching...".into();
                self.dirty = true;
            }
            Err(err) => {
                self.search_panel.error = Some(err.to_string());
            }
        }
    }

    /// Persist config, directory, bookmarks, and full UI session atomically to disk.
    fn persist_all(&mut self) {
        let mut snapshots = HashMap::with_capacity(self.instances.len());
        for (&id, state) in &self.instances {
            snapshots.insert(id, state.to_snapshot());
        }

        let session = SessionState {
            next_instance_id: self.next_instance_id,
            dock_layout: SavedDockNode::from_dock_state(&self.dock_state),
            instances: snapshots,
            detached_windows: self
                .detached_windows
                .iter()
                .map(|w| DetachedWindowSnapshot {
                    instance_id: w.instance_id,
                    rect: w.saved_rect.or(w.initial_rect),
                })
                .collect(),
            last_focused_instance: self.last_focused_instance,
            global_search: self.search_panel.to_snapshot(),
        };

        if let Err(err) = write_json_atomic(&self.paths.config_file(), &self.config) {
            eprintln!("guides: failed to save config: {err}");
        }
        if let Err(err) = write_json_atomic(&self.paths.directory_file(), &self.directory) {
            eprintln!("guides: failed to save guide directory: {err}");
        }
        if let Err(err) = write_json_atomic(&self.paths.bookmarks_file(), &self.bookmarks) {
            eprintln!("guides: failed to save bookmarks: {err}");
        }
        if let Err(err) = write_json_atomic(&self.paths.session_file(), &session) {
            eprintln!("guides: failed to save session: {err}");
        }

        self.dirty = false;
        self.last_save = Instant::now();
    }

    /// Apply all queued `AppAction`s collected during the frame.
    fn process_actions(&mut self, ctx: &Context, actions: Vec<AppAction>) {
        for action in actions {
            match action {
                AppAction::BrowseOpenGuide => {
                    let mut dialog = rfd::FileDialog::new()
                        .set_title("Open Norton Guide")
                        .add_filter("Norton Guides", &["ng", "NG"]);
                    if let Some(dir) = &self.config.last_open_dir
                        && dir.is_dir()
                    {
                        dialog = dialog.set_directory(dir);
                    }
                    if let Some(paths) = dialog.pick_files() {
                        if let Some(parent) = paths.first().and_then(|p| p.parent()) {
                            self.config.last_open_dir = Some(parent.to_path_buf());
                        }
                        for path in paths {
                            self.open_guide(path, None, None, false);
                        }
                        self.dirty = true;
                    }
                }
                AppAction::BrowseAddDirectoryFiles => {
                    let mut dialog = rfd::FileDialog::new()
                        .set_title("Add Norton Guide(s) to Directory")
                        .add_filter("Norton Guides", &["ng", "NG"]);
                    if let Some(dir) = &self.config.last_add_dir
                        && dir.is_dir()
                    {
                        dialog = dialog.set_directory(dir);
                    }
                    if let Some(paths) = dialog.pick_files() {
                        if let Some(parent) = paths.first().and_then(|p| p.parent()) {
                            self.config.last_add_dir = Some(parent.to_path_buf());
                        }
                        let mut added = 0usize;
                        let mut errors = 0usize;
                        for path in paths {
                            match self.directory.add_file(&path) {
                                Ok(true) => added += 1,
                                Ok(false) => {}
                                Err(_) => errors += 1,
                            }
                        }
                        if errors > 0 {
                            self.show_toast(format!(
                                "Added {added} guide(s) ({errors} invalid/unreadable)"
                            ));
                        } else {
                            self.show_toast(format!("Added {added} guide(s) to directory"));
                        }
                        self.dirty = true;
                    }
                }
                AppAction::BrowseAddDirectoryFolder => {
                    let mut dialog =
                        rfd::FileDialog::new().set_title("Scan Folder for Norton Guides");
                    if let Some(dir) = &self.config.last_add_dir
                        && dir.is_dir()
                    {
                        dialog = dialog.set_directory(dir);
                    }
                    if let Some(folder) = dialog.pick_folder() {
                        self.config.last_add_dir = Some(folder.clone());
                        let (added, skipped) = self.directory.add_folder(&folder);
                        self.show_toast(format!(
                            "Folder scan complete: added {added} guide(s) ({skipped} skipped)"
                        ));
                        self.dirty = true;
                    }
                }
                AppAction::OpenGuide {
                    path,
                    offset,
                    line,
                    force_new_tab,
                } => {
                    self.open_guide(path, offset, line, force_new_tab);
                }
                AppAction::OpenGuideInNewWindow { path, offset, line } => {
                    self.open_guide_in_new_window(path, offset, line);
                }
                AppAction::DuplicateInstance(id) => {
                    if let Some(state) = self.instances.get(&id) {
                        let path = state.path.clone();
                        let offset = state.current_entry.as_ref().map(|e| e.offset);
                        let line = state.selected_line;
                        self.open_guide(path, offset, line, true);
                    }
                }
                AppAction::DetachToWindow(id) => self.detach_to_window(id),
                AppAction::AttachToMainWindow(id) => self.attach_to_main_window(id),
                AppAction::CloseInstance(id) => self.close_instance(id),
                AppAction::CloseOtherTabs(id) => self.close_other_tabs(id),
                AppAction::LocateMissingGuide(id) => {
                    let mut dialog = rfd::FileDialog::new()
                        .set_title("Locate Norton Guide")
                        .add_filter("Norton Guides", &["ng", "NG"]);
                    if let Some(dir) = &self.config.last_open_dir
                        && dir.is_dir()
                    {
                        dialog = dialog.set_directory(dir);
                    }
                    if let Some(new_path) = dialog.pick_file()
                        && let Some(state) = self.instances.get_mut(&id)
                    {
                        state.path = new_path;
                        state.reload(None, None);
                        self.dirty = true;
                    }
                }
                AppAction::RetryLoadGuide(id) => {
                    if let Some(state) = self.instances.get_mut(&id) {
                        let off = state.current_entry.as_ref().map(|e| e.offset);
                        let line = state.selected_line;
                        state.reload(off, line);
                    }
                }
                AppAction::FocusInstance(id) => {
                    self.last_focused_instance = Some(id);
                }
                AppAction::RemoveFromDirectory(path) => {
                    if self.directory.remove_by_path(&path) {
                        self.show_toast("Removed guide from directory");
                        self.dirty = true;
                    }
                }
                AppAction::PruneDirectory => {
                    let removed = self.directory.prune_missing();
                    self.show_toast(format!("Pruned {removed} missing guide(s)"));
                    self.dirty = true;
                }
                AppAction::ShowCredits(credits) => {
                    self.dialogs.open_credits(ctx, credits);
                }
                AppAction::ShowCreditsForPath(path) => match Header::open(&path) {
                    Ok(header) => self
                        .dialogs
                        .open_credits(ctx, GuideCredits::new(path, header)),
                    Err(err) => self.show_toast(format!("Could not read credits: {err}")),
                },
                AppAction::PromptAddBookmark(id) => {
                    if let Some(state) = self.instances.get(&id)
                        && let Some(entry) = &state.current_entry
                    {
                        let default_name = entry.preview_title();
                        self.dialogs.bookmark = Some(BookmarkDialogMode::Add {
                            name: default_name,
                            guide_path: state.path.clone(),
                            guide_title: state.display_title(),
                            entry_offset: entry.offset,
                            line_index: state.selected_line,
                        });
                    }
                }
                AppAction::PromptRenameBookmark(bm_id) => {
                    if let Some(bm) = self.bookmarks.items.iter().find(|b| b.id == bm_id) {
                        self.dialogs.bookmark = Some(BookmarkDialogMode::Rename {
                            id: bm_id,
                            name: bm.name.clone(),
                        });
                    }
                }
                AppAction::DeleteBookmark(bm_id) => {
                    if self.bookmarks.remove(bm_id) {
                        self.show_toast("Deleted bookmark");
                        self.dirty = true;
                    }
                }
                AppAction::CopyToClipboard { text, label } => {
                    ctx.copy_text(text);
                    self.show_toast(label);
                }
                AppAction::RevealInFileManager(path) => {
                    if let Err(err) = reveal_in_file_manager(&path) {
                        self.show_toast(format!("Could not open file location: {err}"));
                    }
                }
                AppAction::SaveEntryToFile {
                    suggested_name,
                    content,
                    is_source,
                } => {
                    let mut dialog = rfd::FileDialog::new()
                        .set_title(if is_source {
                            "Save Entry as NG Source"
                        } else {
                            "Save Entry as Plain Text"
                        })
                        .set_file_name(&suggested_name);
                    if let Some(dir) = &self.config.last_export_dir
                        && dir.is_dir()
                    {
                        dialog = dialog.set_directory(dir);
                    }
                    if let Some(dest) = dialog.save_file() {
                        if let Some(parent) = dest.parent() {
                            self.config.last_export_dir = Some(parent.to_path_buf());
                        }
                        match std::fs::write(&dest, content) {
                            Ok(_) => self.show_toast(format!("Saved to {}", dest.display())),
                            Err(err) => self.show_toast(format!("Save failed: {err}")),
                        }
                        self.dirty = true;
                    }
                }
                AppAction::StartGlobalSearch => self.start_global_search(ctx),
                AppAction::StopGlobalSearch => {
                    self.search_manager.stop();
                    self.search_panel.status =
                        format!("Stopped — {} hits", self.search_panel.hits.len());
                    self.dirty = true;
                }
                AppAction::ClearGlobalSearch => {
                    self.search_panel.hits.clear();
                    self.search_panel.status.clear();
                    self.search_panel.error = None;
                    self.dirty = true;
                }
                AppAction::CycleTab { forward } => {
                    self.cycle_focused_pane_tab(forward);
                }
                AppAction::ToggleAbout => {
                    self.dialogs.toggle_about(ctx);
                }
                AppAction::MarkDirty => {
                    self.dirty = true;
                }
                AppAction::ApplyAppearance => {
                    apply_theme(ctx, self.config.theme);
                    apply_guide_font(
                        ctx,
                        &self.font_catalog,
                        &self.config.font_family,
                        self.config.use_system_ui_font,
                    );
                    apply_platform_style(ctx);
                    self.dirty = true;
                }
            }
        }
    }

    #[cfg(not(target_os = "macos"))]
    fn show_top_menu_bar(&mut self, ui: &mut Ui, actions: &mut Vec<AppAction>) {
        let active_id = self.active_instance_id();
        let has_active = active_id.is_some();

        egui::Panel::top("main_menu_bar").show(ui, |ui| {
            MenuBar::new().ui(ui, |ui| {
                ui.menu_button("File", |ui| {
                    if ui.button("Open Guide...  (Cmd/Ctrl+O)").clicked() {
                        actions.push(AppAction::BrowseOpenGuide);
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Add Guide(s) to Directory...").clicked() {
                        actions.push(AppAction::BrowseAddDirectoryFiles);
                        ui.close();
                    }
                    if ui.button("Scan Folder for Guides...").clicked() {
                        actions.push(AppAction::BrowseAddDirectoryFolder);
                        ui.close();
                    }
                    ui.separator();
                    if let Some(id) = active_id
                        && let Some(state) = self.instances.get(&id)
                        && let Some(entry) = &state.current_entry
                    {
                        let title = state.display_title();
                        if ui.button("Save Entry as Plain Text...").clicked() {
                            actions.push(AppAction::SaveEntryToFile {
                                suggested_name: format!("{title}.txt"),
                                content: entry.plain_text(),
                                is_source: false,
                            });
                            ui.close();
                        }
                        if ui.button("Save Entry as NG Source...").clicked() {
                            actions.push(AppAction::SaveEntryToFile {
                                suggested_name: format!("{title}.ngo"),
                                content: entry.source_text(),
                                is_source: true,
                            });
                            ui.close();
                        }
                        ui.separator();
                    }
                    if ui
                        .add_enabled(has_active, egui::Button::new("Close Tab  (Cmd/Ctrl+W)"))
                        .clicked()
                        && let Some(id) = active_id
                    {
                        actions.push(AppAction::CloseInstance(id));
                        ui.close();
                    }
                    let close_others_target = self.close_other_tabs_target();
                    if ui
                        .add_enabled(
                            close_others_target.is_some(),
                            egui::Button::new("Close Other Tabs  (Cmd/Ctrl+Alt+W)"),
                        )
                        .clicked()
                        && let Some(id) = close_others_target
                    {
                        actions.push(AppAction::CloseOtherTabs(id));
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Preferences...").clicked() {
                        self.dialogs.open_preferences(ui.ctx());
                        ui.close();
                    }
                    if ui.button("Quit").clicked() {
                        self.persist_all();
                        ui.ctx().send_viewport_cmd(ViewportCommand::Close);
                        ui.close();
                    }
                });

                ui.menu_button("Edit", |ui| {
                    let entry_and_line = active_id
                        .and_then(|id| self.instances.get(&id))
                        .and_then(|s| s.current_entry.as_ref().map(|e| (e, s.selected_line)));

                    let has_entry = entry_and_line.is_some();
                    let selected_line_text = entry_and_line
                        .and_then(|(e, idx)| idx.and_then(|i| e.lines.get(i)))
                        .map(|l| l.plain.clone());

                    if ui
                        .add_enabled(has_entry, egui::Button::new("Copy Entry (Plain Text)"))
                        .clicked()
                        && let Some((entry, _)) = entry_and_line
                    {
                        actions.push(AppAction::CopyToClipboard {
                            text: entry.plain_text(),
                            label: "Copied entry text to clipboard".into(),
                        });
                        ui.close();
                    }
                    if ui
                        .add_enabled(has_entry, egui::Button::new("Copy Entry (NG Source)"))
                        .clicked()
                        && let Some((entry, _)) = entry_and_line
                    {
                        actions.push(AppAction::CopyToClipboard {
                            text: entry.source_text(),
                            label: "Copied NG source to clipboard".into(),
                        });
                        ui.close();
                    }
                    if ui
                        .add_enabled(
                            selected_line_text.is_some(),
                            egui::Button::new("Copy Selected Line"),
                        )
                        .clicked()
                        && let Some(line) = selected_line_text
                    {
                        actions.push(AppAction::CopyToClipboard {
                            text: line,
                            label: "Copied line to clipboard".into(),
                        });
                        ui.close();
                    }
                });

                ui.menu_button("Navigate", |ui| {
                    if let Some(id) = active_id
                        && let Some(state) = self.instances.get_mut(&id)
                    {
                        if ui
                            .add_enabled(state.history.can_go_back(), egui::Button::new("Back"))
                            .clicked()
                        {
                            state.go_back();
                            actions.push(AppAction::MarkDirty);
                            ui.close();
                        }
                        if ui
                            .add_enabled(
                                state.history.can_go_forward(),
                                egui::Button::new("Forward"),
                            )
                            .clicked()
                        {
                            state.go_forward();
                            actions.push(AppAction::MarkDirty);
                            ui.close();
                        }
                        ui.separator();
                        let can_parent = state
                            .current_entry
                            .as_ref()
                            .is_some_and(|e| e.parent.exists());
                        let can_prev = state
                            .current_entry
                            .as_ref()
                            .is_some_and(|e| e.previous.is_some());
                        let can_next = state
                            .current_entry
                            .as_ref()
                            .is_some_and(|e| e.next.is_some());

                        if ui
                            .add_enabled(can_parent, egui::Button::new("Up to Parent"))
                            .clicked()
                        {
                            state.go_parent();
                            actions.push(AppAction::MarkDirty);
                            ui.close();
                        }
                        if ui
                            .add_enabled(can_prev, egui::Button::new("Previous Entry"))
                            .clicked()
                        {
                            state.go_previous();
                            actions.push(AppAction::MarkDirty);
                            ui.close();
                        }
                        if ui
                            .add_enabled(can_next, egui::Button::new("Next Entry"))
                            .clicked()
                        {
                            state.go_next();
                            actions.push(AppAction::MarkDirty);
                            ui.close();
                        }
                        if ui.button("Home (First Entry)").clicked() {
                            state.go_home();
                            actions.push(AppAction::MarkDirty);
                            ui.close();
                        }
                    } else {
                        ui.weak("No active guide");
                    }
                });

                ui.menu_button("Search", |ui| {
                    if ui
                        .add_enabled(
                            has_active,
                            egui::Button::new("Find in Current Entry...  (Cmd/Ctrl+F)"),
                        )
                        .clicked()
                        && let Some(id) = active_id
                        && let Some(state) = self.instances.get_mut(&id)
                    {
                        state.find.open = true;
                        state.find.request_focus = true;
                        actions.push(AppAction::MarkDirty);
                        ui.close();
                    }
                    if ui
                        .button("Search Current Guide / Directory...  (Cmd/Ctrl+Shift+F)")
                        .clicked()
                    {
                        self.search_panel.open = true;
                        self.search_panel.request_focus = true;
                        actions.push(AppAction::MarkDirty);
                        ui.close();
                    }
                });

                ui.menu_button("Bookmarks", |ui| {
                    if ui
                        .add_enabled(
                            has_active,
                            egui::Button::new("Bookmark Current Entry...  (Cmd/Ctrl+D)"),
                        )
                        .clicked()
                        && let Some(id) = active_id
                    {
                        actions.push(AppAction::PromptAddBookmark(id));
                        ui.close();
                    }
                    ui.separator();
                    if self.bookmarks.items.is_empty() {
                        ui.weak("No bookmarks yet");
                    } else {
                        let items = self.bookmarks.items.clone();
                        for bm in items {
                            if ui
                                .button(format!("{} ({})", bm.name, bm.guide_title))
                                .clicked()
                            {
                                actions.push(AppAction::OpenGuide {
                                    path: bm.guide_path,
                                    offset: Some(bm.entry_offset),
                                    line: bm.line_index,
                                    force_new_tab: false,
                                });
                                ui.close();
                            }
                        }
                    }
                });

                ui.menu_button("View", |ui| {
                    if ui
                        .checkbox(
                            &mut self.config.sidebar_visible,
                            "Show Sidebar  (Cmd/Ctrl+B)",
                        )
                        .changed()
                    {
                        actions.push(AppAction::MarkDirty);
                    }
                    if ui
                        .checkbox(&mut self.search_panel.open, "Show Global Search Panel")
                        .changed()
                    {
                        actions.push(AppAction::MarkDirty);
                    }
                    ui.separator();
                    if ui
                        .checkbox(
                            &mut self.config.classic_dos_view,
                            "Classic Norton Guide DOS View",
                        )
                        .changed()
                    {
                        actions.push(AppAction::MarkDirty);
                    }
                    ui.separator();
                    ui.menu_button("Sidebar Side", |ui| {
                        if ui
                            .radio_value(&mut self.config.sidebar_side, SidebarSide::Left, "Left")
                            .changed()
                        {
                            actions.push(AppAction::MarkDirty);
                        }
                        if ui
                            .radio_value(&mut self.config.sidebar_side, SidebarSide::Right, "Right")
                            .changed()
                        {
                            actions.push(AppAction::MarkDirty);
                        }
                    });
                    ui.separator();
                    if ui.button("Zoom In  (Cmd/Ctrl+=)").clicked() {
                        self.config.font_size = (self.config.font_size + 1.0).min(28.0);
                        actions.push(AppAction::MarkDirty);
                    }
                    if ui.button("Zoom Out  (Cmd/Ctrl+-)").clicked() {
                        self.config.font_size = (self.config.font_size - 1.0).max(10.0);
                        actions.push(AppAction::MarkDirty);
                    }
                    if ui.button("Reset Font Size  (Cmd/Ctrl+0)").clicked() {
                        self.config.font_size = 14.0;
                        actions.push(AppAction::MarkDirty);
                    }
                });

                ui.menu_button("Window", |ui| {
                    if ui
                        .add_enabled(
                            has_active,
                            egui::Button::new("Detach Current Guide to Window"),
                        )
                        .clicked()
                        && let Some(id) = active_id
                    {
                        actions.push(AppAction::DetachToWindow(id));
                        ui.close();
                    }
                    if ui
                        .add_enabled(
                            !self.detached_windows.is_empty(),
                            egui::Button::new("Attach All Detached Windows"),
                        )
                        .clicked()
                    {
                        let ids: Vec<_> = self
                            .detached_windows
                            .iter()
                            .map(|w| w.instance_id)
                            .collect();
                        for id in ids {
                            actions.push(AppAction::AttachToMainWindow(id));
                        }
                        ui.close();
                    }
                    if !self.detached_windows.is_empty() {
                        ui.separator();
                        ui.weak(format!(
                            "{} detached window(s) open",
                            self.detached_windows.len()
                        ));
                    }
                });

                ui.menu_button("Help", |ui| {
                    if let Some(id) = active_id
                        && let Some(credits) = self.instances.get(&id).and_then(|s| s.credits())
                        && ui.button("Current Guide Credits...").clicked()
                    {
                        actions.push(AppAction::ShowCredits(credits));
                        ui.close();
                    }
                    if ui.button("About & Keyboard Shortcuts...").clicked() {
                        self.dialogs.open_about(ui.ctx());
                        ui.close();
                    }
                });

                // Right-aligned brief toast notification
                if let Some(toast) = &self.toast {
                    if Instant::now() < toast.expires_at {
                        ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.weak(&toast.message);
                        });
                    } else {
                        self.toast = None;
                    }
                }
            });
        });
    }

    #[cfg(target_os = "macos")]
    fn poll_mac_menu(&mut self, ctx: &Context, actions: &mut Vec<AppAction>) {
        let cmds = self.mac_menu.poll_commands();
        if cmds.is_empty() {
            return;
        }
        let active_id = self.active_instance_id();

        for cmd in cmds {
            match cmd {
                MacMenuCommand::About => {
                    self.dialogs.open_about(ctx);
                }
                MacMenuCommand::Preferences => {
                    self.dialogs.open_preferences(ctx);
                }
                MacMenuCommand::Quit => {
                    self.persist_all();
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
                MacMenuCommand::OpenGuide => actions.push(AppAction::BrowseOpenGuide),
                MacMenuCommand::AddDirectoryFiles => {
                    actions.push(AppAction::BrowseAddDirectoryFiles);
                }
                MacMenuCommand::AddDirectoryFolder => {
                    actions.push(AppAction::BrowseAddDirectoryFolder);
                }
                MacMenuCommand::SaveEntryText => {
                    if let Some(id) = active_id
                        && let Some(state) = self.instances.get(&id)
                        && let Some(entry) = &state.current_entry
                    {
                        actions.push(AppAction::SaveEntryToFile {
                            suggested_name: format!("{}.txt", state.display_title()),
                            content: entry.plain_text(),
                            is_source: false,
                        });
                    }
                }
                MacMenuCommand::SaveEntrySource => {
                    if let Some(id) = active_id
                        && let Some(state) = self.instances.get(&id)
                        && let Some(entry) = &state.current_entry
                    {
                        actions.push(AppAction::SaveEntryToFile {
                            suggested_name: format!("{}.ngo", state.display_title()),
                            content: entry.source_text(),
                            is_source: true,
                        });
                    }
                }
                MacMenuCommand::CloseTab => {
                    if !self.dialogs.close_focused_auxiliary_window()
                        && let Some(id) = active_id
                    {
                        actions.push(AppAction::CloseInstance(id));
                    }
                }
                MacMenuCommand::CloseOtherTabs => {
                    if let Some(id) = self.close_other_tabs_target() {
                        actions.push(AppAction::CloseOtherTabs(id));
                    }
                }
                MacMenuCommand::CopyEntryText => {
                    if let Some(id) = active_id
                        && let Some(state) = self.instances.get(&id)
                        && let Some(entry) = &state.current_entry
                    {
                        actions.push(AppAction::CopyToClipboard {
                            text: entry.plain_text(),
                            label: "Copied entry text to clipboard".into(),
                        });
                    }
                }
                MacMenuCommand::CopyEntrySource => {
                    if let Some(id) = active_id
                        && let Some(state) = self.instances.get(&id)
                        && let Some(entry) = &state.current_entry
                    {
                        actions.push(AppAction::CopyToClipboard {
                            text: entry.source_text(),
                            label: "Copied NG source to clipboard".into(),
                        });
                    }
                }
                MacMenuCommand::CopySelectedLine => {
                    if let Some(id) = active_id
                        && let Some(state) = self.instances.get(&id)
                        && let Some(entry) = &state.current_entry
                        && let Some(line_idx) = state.selected_line
                        && let Some(line) = entry.lines.get(line_idx)
                    {
                        actions.push(AppAction::CopyToClipboard {
                            text: line.plain.clone(),
                            label: "Copied line to clipboard".into(),
                        });
                    }
                }
                MacMenuCommand::NavigateBack => {
                    if let Some(id) = active_id
                        && let Some(state) = self.instances.get_mut(&id)
                        && state.go_back()
                    {
                        actions.push(AppAction::MarkDirty);
                    }
                }
                MacMenuCommand::NavigateForward => {
                    if let Some(id) = active_id
                        && let Some(state) = self.instances.get_mut(&id)
                        && state.go_forward()
                    {
                        actions.push(AppAction::MarkDirty);
                    }
                }
                MacMenuCommand::NavigateParent => {
                    if let Some(id) = active_id
                        && let Some(state) = self.instances.get_mut(&id)
                        && state.go_parent()
                    {
                        actions.push(AppAction::MarkDirty);
                    }
                }
                MacMenuCommand::NavigatePrevious => {
                    if let Some(id) = active_id
                        && let Some(state) = self.instances.get_mut(&id)
                        && state.go_previous()
                    {
                        actions.push(AppAction::MarkDirty);
                    }
                }
                MacMenuCommand::NavigateNext => {
                    if let Some(id) = active_id
                        && let Some(state) = self.instances.get_mut(&id)
                        && state.go_next()
                    {
                        actions.push(AppAction::MarkDirty);
                    }
                }
                MacMenuCommand::NavigateHome => {
                    if let Some(id) = active_id
                        && let Some(state) = self.instances.get_mut(&id)
                        && state.go_home()
                    {
                        actions.push(AppAction::MarkDirty);
                    }
                }
                MacMenuCommand::FindInEntry => {
                    if let Some(id) = active_id
                        && let Some(state) = self.instances.get_mut(&id)
                    {
                        state.find.open = true;
                        state.find.request_focus = true;
                        actions.push(AppAction::MarkDirty);
                    }
                }
                MacMenuCommand::FindNextInEntry => {
                    if let Some(id) = active_id
                        && let Some(state) = self.instances.get_mut(&id)
                        && !state.find.query.is_empty()
                    {
                        state.find.open = true;
                        state.find_next(self.config.short_entry_prefer_bol);
                    }
                }
                MacMenuCommand::FindPrevInEntry => {
                    if let Some(id) = active_id
                        && let Some(state) = self.instances.get_mut(&id)
                        && !state.find.query.is_empty()
                    {
                        state.find.open = true;
                        state.find_prev(self.config.short_entry_prefer_bol);
                    }
                }
                MacMenuCommand::GlobalSearch => {
                    self.search_panel.open = true;
                    self.search_panel.request_focus = true;
                    actions.push(AppAction::MarkDirty);
                }
                MacMenuCommand::AddBookmark => {
                    if let Some(id) = active_id {
                        actions.push(AppAction::PromptAddBookmark(id));
                    }
                }
                MacMenuCommand::OpenBookmark(bm_id) => {
                    if let Some(bm) = self.bookmarks.items.iter().find(|b| b.id == bm_id).cloned() {
                        actions.push(AppAction::OpenGuide {
                            path: bm.guide_path,
                            offset: Some(bm.entry_offset),
                            line: bm.line_index,
                            force_new_tab: false,
                        });
                    }
                }
                MacMenuCommand::ToggleSidebar => {
                    self.config.sidebar_visible = !self.config.sidebar_visible;
                    actions.push(AppAction::MarkDirty);
                }
                MacMenuCommand::ToggleSearchPanel => {
                    self.search_panel.open = !self.search_panel.open;
                    actions.push(AppAction::MarkDirty);
                }
                MacMenuCommand::ToggleClassicDos => {
                    self.config.classic_dos_view = !self.config.classic_dos_view;
                    actions.push(AppAction::MarkDirty);
                }
                MacMenuCommand::SetSidebarSide(side) => {
                    self.config.sidebar_side = side;
                    actions.push(AppAction::MarkDirty);
                }
                MacMenuCommand::ZoomIn => {
                    self.config.font_size = (self.config.font_size + 1.0).min(28.0);
                    actions.push(AppAction::MarkDirty);
                }
                MacMenuCommand::ZoomOut => {
                    self.config.font_size = (self.config.font_size - 1.0).max(10.0);
                    actions.push(AppAction::MarkDirty);
                }
                MacMenuCommand::ZoomReset => {
                    self.config.font_size = 14.0;
                    actions.push(AppAction::MarkDirty);
                }
                MacMenuCommand::DetachCurrentGuide => {
                    if let Some(id) = active_id {
                        actions.push(AppAction::DetachToWindow(id));
                    }
                }
                MacMenuCommand::AttachAllWindows => {
                    let ids: Vec<_> = self
                        .detached_windows
                        .iter()
                        .map(|w| w.instance_id)
                        .collect();
                    for id in ids {
                        actions.push(AppAction::AttachToMainWindow(id));
                    }
                }
                MacMenuCommand::CurrentGuideCredits => {
                    if let Some(id) = active_id
                        && let Some(credits) = self.instances.get(&id).and_then(|s| s.credits())
                    {
                        actions.push(AppAction::ShowCredits(credits));
                    }
                }
            }
        }
    }

    #[cfg(target_os = "macos")]
    fn sync_mac_menu(&mut self) {
        let active_id = self.active_instance_id();
        let aux_focused = self.dialogs.has_focused_auxiliary_window();
        let can_close_other_tabs = !aux_focused && self.close_other_tabs_target().is_some();
        let active = active_id.and_then(|id| self.instances.get(&id));
        let entry = active.and_then(|s| s.current_entry.as_ref());

        let snapshot = MenuStateSnapshot {
            has_active: active.is_some(),
            can_close: active.is_some() || aux_focused,
            can_close_other_tabs,
            has_entry: entry.is_some(),
            has_selected_line: entry
                .zip(active.and_then(|s| s.selected_line))
                .is_some_and(|(e, idx)| idx < e.lines.len()),
            has_find_query: active.is_some_and(|s| !s.find.query.is_empty()),
            can_back: active.is_some_and(|s| s.history.can_go_back()),
            can_forward: active.is_some_and(|s| s.history.can_go_forward()),
            can_parent: entry.is_some_and(|e| e.parent.exists()),
            can_prev: entry.is_some_and(|e| e.previous.is_some()),
            can_next: entry.is_some_and(|e| e.next.is_some()),
            has_credits: active.is_some_and(|s| s.guide.is_some()),
            has_detached: !self.detached_windows.is_empty(),
            sidebar_visible: self.config.sidebar_visible,
            search_open: self.search_panel.open,
            classic_dos: self.config.classic_dos_view,
            sidebar_side: self.config.sidebar_side,
            bookmarks: self
                .bookmarks
                .items
                .iter()
                .map(|b| (b.id, b.name.clone(), b.guide_title.clone()))
                .collect(),
        };

        self.mac_menu.sync(snapshot);
    }

    fn show_toast_overlay(&mut self, ctx: &Context) {
        let Some(toast) = &self.toast else {
            return;
        };
        if Instant::now() >= toast.expires_at {
            self.toast = None;
            return;
        }
        let message = toast.message.clone();
        egui::Area::new(egui::Id::unique("guides_status_toast"))
            .anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(-14.0, -32.0))
            .interactable(false)
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style())
                    .inner_margin(egui::Margin::symmetric(10, 6))
                    .show(ui, |ui| {
                        ui.label(message);
                    });
            });
    }

    fn show_detached_windows(&mut self, ctx: &Context, actions: &mut Vec<AppAction>) {
        // Render every detached native OS window using `show_viewport_immediate`.
        let mut to_close = Vec::new();
        let mut updated_rects: Vec<(usize, WindowRect)> = Vec::new();

        for idx in 0..self.detached_windows.len() {
            let instance_id = self.detached_windows[idx].instance_id;
            let viewport_id = self.detached_windows[idx].viewport_id;
            let initial_rect = self.detached_windows[idx].initial_rect;
            let prev_saved_rect = self.detached_windows[idx].saved_rect;

            let title = self
                .instances
                .get(&instance_id)
                .map(|s| format!("{} — Guides", s.display_title()))
                .unwrap_or_else(|| "Guides".to_string());

            let mut builder = ViewportBuilder::default()
                .with_app_id(crate::icon::APP_ID)
                .with_title(title)
                .with_min_inner_size([480.0, 360.0]);

            if let Some(r) = initial_rect {
                builder = builder
                    .with_position([r.x, r.y])
                    .with_inner_size([r.width.max(480.0), r.height.max(360.0)]);
            } else {
                builder = builder.with_inner_size([780.0, 580.0]);
            }

            let config = &self.config;
            let instances = &mut self.instances;

            ctx.show_viewport_immediate(viewport_id, builder, |ui, _class| {
                let win_ctx = ui.ctx().clone();
                if win_ctx.input(|i| i.viewport().close_requested()) {
                    to_close.push(instance_id);
                    return;
                }

                // Track detached window position (outer_rect.min) and inner size (inner_rect.size)
                // for sticky session persistence without feeding it back into ViewportBuilder.
                let (outer_opt, inner_opt) =
                    win_ctx.input(|i| (i.viewport().outer_rect, i.viewport().inner_rect));
                if let (Some(outer), Some(inner)) = (outer_opt, inner_opt) {
                    let current = WindowRect {
                        x: outer.min.x,
                        y: outer.min.y,
                        width: inner.width(),
                        height: inner.height(),
                    };
                    let changed = prev_saved_rect.is_none_or(|prev| {
                        (prev.x - current.x).abs() > 2.0
                            || (prev.y - current.y).abs() > 2.0
                            || (prev.width - current.width).abs() > 2.0
                            || (prev.height - current.height).abs() > 2.0
                    });
                    if changed {
                        updated_rects.push((idx, current));
                    }
                }

                if win_ctx.input(|i| i.viewport().focused == Some(true)) {
                    actions.push(AppAction::FocusInstance(instance_id));
                }

                // Window-local Ctrl+W closes just this detached window (on macOS, Cmd+W comes via NSMenu).
                #[cfg(not(target_os = "macos"))]
                if win_ctx.input(|i| {
                    i.modifiers.command
                        && !i.modifiers.alt
                        && !i.modifiers.shift
                        && i.key_pressed(Key::W)
                }) {
                    to_close.push(instance_id);
                    return;
                }

                let text_focused = win_ctx.egui_wants_keyboard_input();

                CentralPanel::default()
                    .frame(egui::Frame::central_panel(ui.style()).inner_margin(0.0))
                    .show(ui, |ui| {
                        if let Some(state) = instances.get_mut(&instance_id) {
                            handle_guide_shortcuts(
                                &win_ctx,
                                state,
                                config,
                                text_focused,
                                false,
                                actions,
                            );
                            show_guide_view(ui, state, config, true, actions);
                        }
                    });
            });
        }

        for (idx, rect) in updated_rects {
            if let Some(win) = self.detached_windows.get_mut(idx) {
                win.saved_rect = Some(rect);
                self.dirty = true;
            }
        }
        for id in to_close {
            actions.push(AppAction::CloseInstance(id));
        }
    }

    fn handle_dropped_files(&mut self, ctx: &Context, actions: &mut Vec<AppAction>) {
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .collect()
        });
        for path in dropped {
            if path.is_dir() {
                let (added, _) = self.directory.add_folder(&path);
                if added > 0 {
                    self.show_toast(format!("Added {added} guide(s) from dropped folder"));
                    self.dirty = true;
                }
            } else if path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("ng"))
            {
                let _ = self.directory.add_file(&path);
                actions.push(AppAction::OpenGuide {
                    path,
                    offset: None,
                    line: None,
                    force_new_tab: false,
                });
            }
        }
    }
}

impl eframe::App for GuidesApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.poll_search_events();

        let mut actions = Vec::new();
        #[cfg(target_os = "macos")]
        {
            if crate::render::platform_style::take_system_colors_changed() {
                apply_platform_style(&ctx);
            }
            self.poll_mac_menu(&ctx, &mut actions);
            let pending_files = macos_open_files::take_pending_open_files();
            if !pending_files.is_empty() {
                for path in pending_files {
                    actions.push(AppAction::OpenGuide {
                        path,
                        offset: None,
                        line: None,
                        force_new_tab: false,
                    });
                }
                ctx.send_viewport_cmd(ViewportCommand::Focus);
            }
        }
        self.handle_dropped_files(&ctx, &mut actions);

        // Allow Esc to dismiss the topmost open modal dialog cleanly.
        if self.dialogs.any_open()
            && !ctx.egui_wants_keyboard_input()
            && ctx.input(|i| i.key_pressed(egui::Key::Escape))
        {
            self.dialogs.close_topmost();
        }

        // Global + active-tab keyboard shortcuts for the main window.
        let modal_open = self.dialogs.any_open();
        let focused_id = self.active_instance_id();
        let is_focused_docked =
            focused_id.is_some_and(|id| !self.detached_windows.iter().any(|w| w.instance_id == id));
        {
            let focused_tab = if is_focused_docked {
                focused_id.and_then(|id| self.instances.get_mut(&id))
            } else {
                None
            };
            handle_global_shortcuts(
                &ctx,
                &mut self.config,
                &mut self.search_panel,
                focused_tab,
                if is_focused_docked { focused_id } else { None },
                modal_open,
                &mut actions,
            );
        }

        // 1. Top Menu Bar (in-window on Linux/Windows; macOS uses native NSMenu)
        #[cfg(not(target_os = "macos"))]
        self.show_top_menu_bar(ui, &mut actions);

        // 2. Collapsible Guide Directory / Bookmarks Sidebar
        show_sidebar(
            ui,
            &mut self.config,
            &mut self.directory,
            &mut self.bookmarks,
            focused_id,
            &mut actions,
        );

        // 3. Collapsible Bottom Global Search Panel
        show_search_panel(
            ui,
            &mut self.search_panel,
            &mut self.config,
            &self.search_manager,
            focused_id.is_some(),
            self.directory.guides.len(),
            &mut actions,
        );

        // 4. Center Multi-Guide Docking Area (or Welcome Panel when empty)
        let docked_tab_count = self.dock_state.iter_all_tabs().count();
        CentralPanel::default()
            .frame(egui::Frame::central_panel(ui.style()).inner_margin(0.0))
            .show(ui, |ui| {
                if docked_tab_count > 0 {
                    let style = DockStyle::from_egui(ui.style().as_ref());
                    let mut viewer = GuideTabViewer {
                        instances: &mut self.instances,
                        config: &self.config,
                        actions: &mut actions,
                        docked_tab_count,
                    };
                    DockArea::new(&mut self.dock_state)
                        .style(style)
                        .show_leaf_collapse_buttons(false)
                        .show_inside(ui, &mut viewer);
                } else {
                    show_welcome_panel(ui, self.directory.guides.len(), &mut actions);
                }
            });

        // 5. Detached native OS windows
        self.show_detached_windows(&ctx, &mut actions);

        // 6. Modal / auxiliary dialogs
        show_dialogs(
            &ctx,
            &mut self.dialogs,
            &mut self.config,
            &mut self.bookmarks,
            &self.font_catalog,
            &mut actions,
        );

        // 7. Apply queued actions
        self.process_actions(&ctx, actions);

        // 7b. Sync native macOS menu state & render floating toast pill
        #[cfg(target_os = "macos")]
        self.sync_mac_menu();
        self.show_toast_overlay(&ctx);

        // 8. Debounced autosave (persists state within 2 seconds of changes)
        if self.dirty && self.last_save.elapsed() >= Duration::from_secs(2) {
            self.persist_all();
        }
    }

    fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        visuals.window_fill().to_normalized_gamma_f32()
    }

    fn save(&mut self, _storage: &mut dyn eframe::Storage) {
        self.persist_all();
    }

    fn on_exit(&mut self) {
        self.search_manager.stop();
        self.persist_all();
    }
}

fn show_welcome_panel(ui: &mut Ui, directory_count: usize, actions: &mut Vec<AppAction>) {
    ui.centered_and_justified(|ui| {
        ui.vertical_centered(|ui| {
            ui.add_space(40.0);
            ui.heading(RichText::new("Norton Guide Reader").size(24.0));
            ui.add_space(8.0);
            ui.weak("Open a .ng guide file, drop guides onto this window, or pick one from the Guide Directory.");
            ui.add_space(18.0);
            ui.horizontal(|ui| {
                ui.add_space((ui.available_width() * 0.5 - 170.0).max(0.0));
                if ui.button("Open Guide...").clicked() {
                    actions.push(AppAction::BrowseOpenGuide);
                }
                if ui.button("Add Guide(s) to Directory...").clicked() {
                    actions.push(AppAction::BrowseAddDirectoryFiles);
                }
                if ui.button("Scan Folder...").clicked() {
                    actions.push(AppAction::BrowseAddDirectoryFolder);
                }
            });
            if directory_count > 0 {
                ui.add_space(12.0);
                ui.weak(format!(
                    "{directory_count} guide(s) registered in your directory."
                ));
            }
        });
    });
}

fn viewport_id_for(id: GuideInstanceId) -> ViewportId {
    ViewportId::from_hash_of(("detached_guide_window", id))
}

fn apply_theme(ctx: &Context, theme: ThemeMode) {
    let pref = match theme {
        ThemeMode::System => ThemePreference::System,
        ThemeMode::Dark => ThemePreference::Dark,
        ThemeMode::Light => ThemePreference::Light,
    };
    ctx.set_theme(pref);
}

fn paths_match(a: &Path, b: &Path) -> bool {
    if a == b {
        return true;
    }
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(ca), Ok(cb)) => ca == cb,
        _ => false,
    }
}

/// Close every docked tab except `keep_id`, collapsing empty splits and removing closed
/// instances from `instances`. Returns `true` if at least one tab was closed.
/// Detached window entries (which are absent from `dock_state`) are left untouched.
fn close_other_docked_tabs<T>(
    dock_state: &mut DockState<GuideInstanceId>,
    instances: &mut HashMap<GuideInstanceId, T>,
    keep_id: GuideInstanceId,
) -> bool {
    if dock_state.find_tab_from(|&t| t == keep_id).is_none() {
        return false;
    }

    let to_close: Vec<GuideInstanceId> = dock_state
        .iter_all_tabs()
        .map(|(_, &id)| id)
        .filter(|&id| id != keep_id)
        .collect();

    if to_close.is_empty() {
        return false;
    }

    dock_state.retain_tabs(|&mut id| id == keep_id);
    if let Some(tab_path) = dock_state.find_tab_from(|&t| t == keep_id) {
        let _ = dock_state.set_active_tab(tab_path);
        dock_state.set_focused_node_and_surface(NodePath {
            surface: tab_path.surface,
            node: tab_path.node,
        });
    }

    for id in to_close {
        instances.remove(&id);
    }

    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_dock::NodeIndex;

    fn make_instances(ids: &[u64]) -> HashMap<GuideInstanceId, ()> {
        ids.iter().map(|&n| (GuideInstanceId(n), ())).collect()
    }

    #[test]
    fn close_other_docked_tabs_keeps_target_in_single_pane() {
        let id1 = GuideInstanceId(1);
        let id2 = GuideInstanceId(2);
        let id3 = GuideInstanceId(3);
        let mut dock = DockState::new(vec![id1, id2, id3]);
        let mut instances = make_instances(&[1, 2, 3]);

        // Target an inactive tab (`id2`) to simulate right-click context menu.
        assert!(close_other_docked_tabs(&mut dock, &mut instances, id2));

        let remaining: Vec<GuideInstanceId> = dock.iter_all_tabs().map(|(_, &id)| id).collect();
        assert_eq!(remaining, vec![id2]);
        assert_eq!(dock.find_active_focused().map(|(_, &mut id)| id), Some(id2));
        assert_eq!(instances.len(), 1);
        assert!(instances.contains_key(&id2));
    }

    #[test]
    fn close_other_docked_tabs_closes_across_splits_and_preserves_detached() {
        let id1 = GuideInstanceId(1);
        let id2 = GuideInstanceId(2);
        let id3 = GuideInstanceId(3);
        let detached = GuideInstanceId(99);

        let mut dock = DockState::new(vec![id1]);
        let [_, right] = dock
            .main_surface_mut()
            .split_right(NodeIndex::root(), 0.5, vec![id2]);
        dock.main_surface_mut().split_below(right, 0.5, vec![id3]);

        let mut instances = make_instances(&[1, 2, 3, 99]);

        assert!(close_other_docked_tabs(&mut dock, &mut instances, id3));

        let remaining: Vec<GuideInstanceId> = dock.iter_all_tabs().map(|(_, &id)| id).collect();
        assert_eq!(remaining, vec![id3]);
        assert_eq!(dock.iter_leaves().count(), 1);
        assert_eq!(dock.find_active_focused().map(|(_, &mut id)| id), Some(id3));
        assert!(instances.contains_key(&id3));
        assert!(instances.contains_key(&detached));
        assert!(!instances.contains_key(&id1));
        assert!(!instances.contains_key(&id2));
    }

    #[test]
    fn close_other_docked_tabs_noops_for_single_tab_or_detached_target() {
        let id1 = GuideInstanceId(1);
        let id2 = GuideInstanceId(2);
        let detached = GuideInstanceId(99);

        // Single docked tab -> no-op
        let mut single_dock = DockState::new(vec![id1]);
        let mut single_instances = make_instances(&[1, 99]);
        assert!(!close_other_docked_tabs(
            &mut single_dock,
            &mut single_instances,
            id1
        ));
        assert_eq!(single_dock.iter_all_tabs().count(), 1);
        assert_eq!(single_instances.len(), 2);

        // Detached target (not in dock) -> no-op even with multiple docked tabs
        let mut multi_dock = DockState::new(vec![id1, id2]);
        let mut multi_instances = make_instances(&[1, 2, 99]);
        assert!(!close_other_docked_tabs(
            &mut multi_dock,
            &mut multi_instances,
            detached
        ));
        assert_eq!(multi_dock.iter_all_tabs().count(), 2);
        assert_eq!(multi_instances.len(), 3);
    }
}
