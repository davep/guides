//! Native macOS application menu bar powered by `muda` (`NSMenu` via `init_for_nsapp`).

use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};

use muda::accelerator::{Accelerator, Code, Modifiers};
use muda::{CheckMenuItem, Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem, Submenu};

use crate::storage::SidebarSide;

/// Disable macOS AppKit automatic window tabbing (`[NSWindow setAllowsAutomaticWindowTabbing:NO]`).
///
/// Prevents AppKit from injecting "Show Tab Bar" / "Show All Tabs" into the View menu
/// and from merging detached windows into native OS tabs on top of `egui_dock`'s own tabs.
pub fn disable_automatic_window_tabbing() {
    if let Some(mtm) = objc2::MainThreadMarker::new() {
        objc2_app_kit::NSWindow::setAllowsAutomaticWindowTabbing(false, mtm);
    }
}

// Stable menu item IDs
const ID_ABOUT: &str = "app.about";
const ID_PREFERENCES: &str = "app.preferences";
const ID_QUIT: &str = "app.quit";

const ID_FILE_OPEN: &str = "file.open";
const ID_FILE_ADD_FILES: &str = "file.add_files";
const ID_FILE_ADD_FOLDER: &str = "file.add_folder";
const ID_FILE_SAVE_TEXT: &str = "file.save_text";
const ID_FILE_SAVE_SOURCE: &str = "file.save_source";
const ID_FILE_CLOSE_TAB: &str = "file.close_tab";
const ID_FILE_CLOSE_OTHER_TABS: &str = "file.close_other_tabs";

const ID_EDIT_COPY_TEXT: &str = "edit.copy_text";
const ID_EDIT_COPY_SOURCE: &str = "edit.copy_source";
const ID_EDIT_COPY_LINE: &str = "edit.copy_line";

const ID_NAV_BACK: &str = "nav.back";
const ID_NAV_FORWARD: &str = "nav.forward";
const ID_NAV_PARENT: &str = "nav.parent";
const ID_NAV_PREV: &str = "nav.prev";
const ID_NAV_NEXT: &str = "nav.next";
const ID_NAV_HOME: &str = "nav.home";

const ID_SEARCH_IN_ENTRY: &str = "search.in_entry";
const ID_SEARCH_FIND_NEXT: &str = "search.find_next";
const ID_SEARCH_FIND_PREV: &str = "search.find_prev";
const ID_SEARCH_GLOBAL: &str = "search.global";

const ID_BOOKMARKS_ADD: &str = "bookmarks.add";
const ID_BOOKMARK_PREFIX: &str = "bookmarks.item.";

const ID_VIEW_SIDEBAR: &str = "view.sidebar";
const ID_VIEW_SEARCH_PANEL: &str = "view.search_panel";
const ID_VIEW_CLASSIC_DOS: &str = "view.classic_dos";
const ID_VIEW_SIDEBAR_LEFT: &str = "view.sidebar_left";
const ID_VIEW_SIDEBAR_RIGHT: &str = "view.sidebar_right";
const ID_VIEW_ZOOM_IN: &str = "view.zoom_in";
const ID_VIEW_ZOOM_OUT: &str = "view.zoom_out";
const ID_VIEW_ZOOM_RESET: &str = "view.zoom_reset";

const ID_WINDOW_DETACH: &str = "window.detach";
const ID_WINDOW_ATTACH_ALL: &str = "window.attach_all";

const ID_HELP_CREDITS: &str = "help.credits";
const ID_HELP_SHORTCUTS: &str = "help.shortcuts";

/// Strongly-typed command emitted when the user triggers a native macOS menu item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MacMenuCommand {
    About,
    Preferences,
    Quit,

    OpenGuide,
    AddDirectoryFiles,
    AddDirectoryFolder,
    SaveEntryText,
    SaveEntrySource,
    CloseTab,
    CloseOtherTabs,

    CopyEntryText,
    CopyEntrySource,
    CopySelectedLine,

    NavigateBack,
    NavigateForward,
    NavigateParent,
    NavigatePrevious,
    NavigateNext,
    NavigateHome,

    FindInEntry,
    FindNextInEntry,
    FindPrevInEntry,
    GlobalSearch,

    AddBookmark,
    OpenBookmark(u64),

    ToggleSidebar,
    ToggleSearchPanel,
    ToggleClassicDos,
    SetSidebarSide(SidebarSide),
    ZoomIn,
    ZoomOut,
    ZoomReset,

    DetachCurrentGuide,
    AttachAllWindows,

    CurrentGuideCredits,
}

impl MacMenuCommand {
    fn from_menu_id(id: &MenuId) -> Option<Self> {
        let s = id.as_ref();
        if let Some(rest) = s.strip_prefix(ID_BOOKMARK_PREFIX) {
            return rest.parse::<u64>().ok().map(Self::OpenBookmark);
        }

        Some(match s {
            ID_ABOUT | ID_HELP_SHORTCUTS => Self::About,
            ID_PREFERENCES => Self::Preferences,
            ID_QUIT => Self::Quit,

            ID_FILE_OPEN => Self::OpenGuide,
            ID_FILE_ADD_FILES => Self::AddDirectoryFiles,
            ID_FILE_ADD_FOLDER => Self::AddDirectoryFolder,
            ID_FILE_SAVE_TEXT => Self::SaveEntryText,
            ID_FILE_SAVE_SOURCE => Self::SaveEntrySource,
            ID_FILE_CLOSE_TAB => Self::CloseTab,
            ID_FILE_CLOSE_OTHER_TABS => Self::CloseOtherTabs,

            ID_EDIT_COPY_TEXT => Self::CopyEntryText,
            ID_EDIT_COPY_SOURCE => Self::CopyEntrySource,
            ID_EDIT_COPY_LINE => Self::CopySelectedLine,

            ID_NAV_BACK => Self::NavigateBack,
            ID_NAV_FORWARD => Self::NavigateForward,
            ID_NAV_PARENT => Self::NavigateParent,
            ID_NAV_PREV => Self::NavigatePrevious,
            ID_NAV_NEXT => Self::NavigateNext,
            ID_NAV_HOME => Self::NavigateHome,

            ID_SEARCH_IN_ENTRY => Self::FindInEntry,
            ID_SEARCH_FIND_NEXT => Self::FindNextInEntry,
            ID_SEARCH_FIND_PREV => Self::FindPrevInEntry,
            ID_SEARCH_GLOBAL => Self::GlobalSearch,

            ID_BOOKMARKS_ADD => Self::AddBookmark,

            ID_VIEW_SIDEBAR => Self::ToggleSidebar,
            ID_VIEW_SEARCH_PANEL => Self::ToggleSearchPanel,
            ID_VIEW_CLASSIC_DOS => Self::ToggleClassicDos,
            ID_VIEW_SIDEBAR_LEFT => Self::SetSidebarSide(SidebarSide::Left),
            ID_VIEW_SIDEBAR_RIGHT => Self::SetSidebarSide(SidebarSide::Right),
            ID_VIEW_ZOOM_IN => Self::ZoomIn,
            ID_VIEW_ZOOM_OUT => Self::ZoomOut,
            ID_VIEW_ZOOM_RESET => Self::ZoomReset,

            ID_WINDOW_DETACH => Self::DetachCurrentGuide,
            ID_WINDOW_ATTACH_ALL => Self::AttachAllWindows,

            ID_HELP_CREDITS => Self::CurrentGuideCredits,
            _ => return None,
        })
    }
}

/// Compact snapshot of UI state used to avoid redundant NSMenu mutations each frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuStateSnapshot {
    pub has_active: bool,
    pub can_close: bool,
    pub can_close_other_tabs: bool,
    pub has_entry: bool,
    pub has_selected_line: bool,
    pub has_find_query: bool,
    pub can_back: bool,
    pub can_forward: bool,
    pub can_parent: bool,
    pub can_prev: bool,
    pub can_next: bool,
    pub has_credits: bool,
    pub has_detached: bool,
    pub sidebar_visible: bool,
    pub search_open: bool,
    pub classic_dos: bool,
    pub sidebar_side: SidebarSide,
    /// `(id, name, guide_title)` for each saved bookmark.
    pub bookmarks: Vec<(u64, String, String)>,
}

/// Owns the native macOS `NSMenu` bar and keeps its items synced with `GuidesApp`.
pub struct MacMenuBar {
    _root: Menu,
    rx: Receiver<MenuEvent>,

    // Dynamic enabled items
    item_save_text: MenuItem,
    item_save_source: MenuItem,
    item_close_tab: MenuItem,
    item_close_other_tabs: MenuItem,
    item_copy_text: MenuItem,
    item_copy_source: MenuItem,
    item_copy_line: MenuItem,
    item_nav_back: MenuItem,
    item_nav_forward: MenuItem,
    item_nav_parent: MenuItem,
    item_nav_prev: MenuItem,
    item_nav_next: MenuItem,
    item_nav_home: MenuItem,
    item_find_in_entry: MenuItem,
    item_find_next: MenuItem,
    item_find_prev: MenuItem,
    item_bookmark_add: MenuItem,
    item_detach: MenuItem,
    item_attach_all: MenuItem,
    item_help_credits: MenuItem,

    // Dynamic checked items
    check_sidebar: CheckMenuItem,
    check_search_panel: CheckMenuItem,
    check_classic_dos: CheckMenuItem,
    check_sidebar_left: CheckMenuItem,
    check_sidebar_right: CheckMenuItem,

    // Dynamic Bookmarks submenu
    bookmarks_submenu: Submenu,
    bookmark_items: Vec<MenuItem>,
    empty_bookmarks_item: Option<MenuItem>,

    last_snapshot: Option<MenuStateSnapshot>,
}

impl MacMenuBar {
    /// Build and attach the native macOS menu bar to `NSApp`.
    pub fn new(ctx: &egui::Context) -> Self {
        disable_automatic_window_tabbing();
        let root = Menu::new();

        // 1. App menu (initialized with "" so setting "Guides" after `init_for_nsapp`
        // bypasses AppKit's `isEqualToString:` no-op and overrides the binary name).
        let app_menu = Submenu::new("", true);
        let item_about = MenuItem::with_id(ID_ABOUT, "About Guides", true, None);
        let item_prefs = MenuItem::with_id(
            ID_PREFERENCES,
            "Preferences…",
            true,
            Some(Accelerator::new(Modifiers::META, Code::Comma)),
        );
        let item_quit = MenuItem::with_id(
            ID_QUIT,
            "Quit Guides",
            true,
            Some(Accelerator::new(Modifiers::META, Code::KeyQ)),
        );
        let _ = app_menu.append_items(&[
            &item_about,
            &PredefinedMenuItem::separator(),
            &item_prefs,
            &PredefinedMenuItem::separator(),
            &PredefinedMenuItem::services(None),
            &PredefinedMenuItem::separator(),
            &PredefinedMenuItem::hide(None),
            &PredefinedMenuItem::hide_others(None),
            &PredefinedMenuItem::show_all(None),
            &PredefinedMenuItem::separator(),
            &item_quit,
        ]);

        // 2. File menu
        let file_menu = Submenu::new("File", true);
        let item_open = MenuItem::with_id(
            ID_FILE_OPEN,
            "Open Guide…",
            true,
            Some(Accelerator::new(Modifiers::META, Code::KeyO)),
        );
        let item_add_files =
            MenuItem::with_id(ID_FILE_ADD_FILES, "Add Guide(s) to Directory…", true, None);
        let item_add_folder =
            MenuItem::with_id(ID_FILE_ADD_FOLDER, "Scan Folder for Guides…", true, None);
        let item_save_text =
            MenuItem::with_id(ID_FILE_SAVE_TEXT, "Save Entry as Plain Text…", false, None);
        let item_save_source =
            MenuItem::with_id(ID_FILE_SAVE_SOURCE, "Save Entry as NG Source…", false, None);
        let item_close_tab = MenuItem::with_id(
            ID_FILE_CLOSE_TAB,
            "Close Tab",
            false,
            Some(Accelerator::new(Modifiers::META, Code::KeyW)),
        );
        let item_close_other_tabs = MenuItem::with_id(
            ID_FILE_CLOSE_OTHER_TABS,
            "Close Other Tabs",
            false,
            Some(Accelerator::new(
                Modifiers::META | Modifiers::ALT,
                Code::KeyW,
            )),
        );
        let _ = file_menu.append_items(&[
            &item_open,
            &PredefinedMenuItem::separator(),
            &item_add_files,
            &item_add_folder,
            &PredefinedMenuItem::separator(),
            &item_save_text,
            &item_save_source,
            &PredefinedMenuItem::separator(),
            &item_close_tab,
            &item_close_other_tabs,
        ]);

        // 3. Edit menu (Guide copy commands; avoids intercepting Cmd+C/V/X/A for egui TextEdit)
        let edit_menu = Submenu::new("Edit", true);
        let item_copy_text =
            MenuItem::with_id(ID_EDIT_COPY_TEXT, "Copy Entry (Plain Text)", false, None);
        let item_copy_source =
            MenuItem::with_id(ID_EDIT_COPY_SOURCE, "Copy Entry (NG Source)", false, None);
        let item_copy_line =
            MenuItem::with_id(ID_EDIT_COPY_LINE, "Copy Selected Line", false, None);
        let _ = edit_menu.append_items(&[&item_copy_text, &item_copy_source, &item_copy_line]);

        // 4. Navigate menu
        let nav_menu = Submenu::new("Navigate", true);
        let item_nav_back = MenuItem::with_id(
            ID_NAV_BACK,
            "Back",
            false,
            Some(Accelerator::new(Modifiers::META, Code::BracketLeft)),
        );
        let item_nav_forward = MenuItem::with_id(
            ID_NAV_FORWARD,
            "Forward",
            false,
            Some(Accelerator::new(Modifiers::META, Code::BracketRight)),
        );
        let item_nav_parent = MenuItem::with_id(
            ID_NAV_PARENT,
            "Up to Parent",
            false,
            Some(Accelerator::new(Modifiers::ALT, Code::ArrowUp)),
        );
        let item_nav_prev = MenuItem::with_id(ID_NAV_PREV, "Previous Entry", false, None);
        let item_nav_next = MenuItem::with_id(ID_NAV_NEXT, "Next Entry", false, None);
        let item_nav_home = MenuItem::with_id(ID_NAV_HOME, "Home (First Entry)", false, None);
        let _ = nav_menu.append_items(&[
            &item_nav_back,
            &item_nav_forward,
            &PredefinedMenuItem::separator(),
            &item_nav_parent,
            &item_nav_prev,
            &item_nav_next,
            &item_nav_home,
        ]);

        // 5. Search menu
        let search_menu = Submenu::new("Search", true);
        let item_find_in_entry = MenuItem::with_id(
            ID_SEARCH_IN_ENTRY,
            "Find in Current Entry…",
            false,
            Some(Accelerator::new(Modifiers::META, Code::KeyF)),
        );
        let item_find_next = MenuItem::with_id(
            ID_SEARCH_FIND_NEXT,
            "Find Next in Entry",
            false,
            Some(Accelerator::new(Modifiers::META, Code::KeyG)),
        );
        let item_find_prev = MenuItem::with_id(
            ID_SEARCH_FIND_PREV,
            "Find Previous in Entry",
            false,
            Some(Accelerator::new(
                Modifiers::META | Modifiers::SHIFT,
                Code::KeyG,
            )),
        );
        let item_search_global = MenuItem::with_id(
            ID_SEARCH_GLOBAL,
            "Search Current Guide / Directory…",
            true,
            Some(Accelerator::new(
                Modifiers::META | Modifiers::SHIFT,
                Code::KeyF,
            )),
        );
        let _ = search_menu.append_items(&[
            &item_find_in_entry,
            &item_find_next,
            &item_find_prev,
            &PredefinedMenuItem::separator(),
            &item_search_global,
        ]);

        // 6. Bookmarks menu (dynamically populated in `sync`)
        let bookmarks_submenu = Submenu::new("Bookmarks", true);
        let item_bookmark_add = MenuItem::with_id(
            ID_BOOKMARKS_ADD,
            "Bookmark Current Entry…",
            false,
            Some(Accelerator::new(Modifiers::META, Code::KeyD)),
        );
        let empty_item = MenuItem::new("No bookmarks yet", false, None);
        let _ = bookmarks_submenu.append_items(&[
            &item_bookmark_add,
            &PredefinedMenuItem::separator(),
            &empty_item,
        ]);

        // 7. View menu
        let view_menu = Submenu::new("View", true);
        let check_sidebar = CheckMenuItem::with_id(
            ID_VIEW_SIDEBAR,
            "Show Sidebar",
            true,
            true,
            Some(Accelerator::new(Modifiers::META, Code::KeyB)),
        );
        let check_search_panel = CheckMenuItem::with_id(
            ID_VIEW_SEARCH_PANEL,
            "Show Global Search Panel",
            true,
            false,
            None,
        );
        let check_classic_dos = CheckMenuItem::with_id(
            ID_VIEW_CLASSIC_DOS,
            "Classic Norton Guide DOS View",
            true,
            true,
            None,
        );
        let check_sidebar_left =
            CheckMenuItem::with_id(ID_VIEW_SIDEBAR_LEFT, "Sidebar on Left", true, true, None);
        let check_sidebar_right =
            CheckMenuItem::with_id(ID_VIEW_SIDEBAR_RIGHT, "Sidebar on Right", true, false, None);
        let item_zoom_in = MenuItem::with_id(
            ID_VIEW_ZOOM_IN,
            "Zoom In",
            true,
            Some(Accelerator::new(Modifiers::META, Code::Equal)),
        );
        let item_zoom_out = MenuItem::with_id(
            ID_VIEW_ZOOM_OUT,
            "Zoom Out",
            true,
            Some(Accelerator::new(Modifiers::META, Code::Minus)),
        );
        let item_zoom_reset = MenuItem::with_id(
            ID_VIEW_ZOOM_RESET,
            "Reset Font Size",
            true,
            Some(Accelerator::new(Modifiers::META, Code::Digit0)),
        );
        let _ = view_menu.append_items(&[
            &check_sidebar,
            &check_search_panel,
            &PredefinedMenuItem::separator(),
            &check_classic_dos,
            &PredefinedMenuItem::separator(),
            &check_sidebar_left,
            &check_sidebar_right,
            &PredefinedMenuItem::separator(),
            &item_zoom_in,
            &item_zoom_out,
            &item_zoom_reset,
        ]);

        // 8. Window menu
        let window_menu = Submenu::new("Window", true);
        let item_detach = MenuItem::with_id(
            ID_WINDOW_DETACH,
            "Detach Current Guide to Window",
            false,
            None,
        );
        let item_attach_all = MenuItem::with_id(
            ID_WINDOW_ATTACH_ALL,
            "Attach All Detached Windows",
            false,
            None,
        );
        let _ = window_menu.append_items(&[
            &item_detach,
            &item_attach_all,
            &PredefinedMenuItem::separator(),
            &PredefinedMenuItem::minimize(None),
            &PredefinedMenuItem::zoom(None),
            &PredefinedMenuItem::separator(),
            &PredefinedMenuItem::bring_all_to_front(None),
        ]);

        // 9. Help menu
        let help_menu = Submenu::new("Help", true);
        let item_help_credits =
            MenuItem::with_id(ID_HELP_CREDITS, "Current Guide Credits…", false, None);
        let item_help_shortcuts =
            MenuItem::with_id(ID_HELP_SHORTCUTS, "Keyboard Shortcuts…", true, None);
        let _ = help_menu.append_items(&[&item_help_credits, &item_help_shortcuts]);

        let _ = root.append_items(&[
            &app_menu,
            &file_menu,
            &edit_menu,
            &nav_menu,
            &search_menu,
            &bookmarks_submenu,
            &view_menu,
            &window_menu,
            &help_menu,
        ]);

        // Attach to NSApp, then set the app menu title to "Guides" (forcing AppKit
        // to replace the unbundled executable name) and register Window & Help menus.
        root.init_for_nsapp();
        app_menu.set_text("Guides");
        window_menu.set_as_windows_menu_for_nsapp();
        help_menu.set_as_help_menu_for_nsapp();

        // Forward menu events to a channel and wake egui immediately on click.
        let (tx, rx) = mpsc::channel();
        let repaint_ctx = ctx.clone();
        MenuEvent::set_event_handler(Some(Arc::new(move |event| {
            let _ = tx.send(event);
            repaint_ctx.request_repaint();
        })));

        Self {
            _root: root,
            rx,
            item_save_text,
            item_save_source,
            item_close_tab,
            item_close_other_tabs,
            item_copy_text,
            item_copy_source,
            item_copy_line,
            item_nav_back,
            item_nav_forward,
            item_nav_parent,
            item_nav_prev,
            item_nav_next,
            item_nav_home,
            item_find_in_entry,
            item_find_next,
            item_find_prev,
            item_bookmark_add,
            item_detach,
            item_attach_all,
            item_help_credits,
            check_sidebar,
            check_search_panel,
            check_classic_dos,
            check_sidebar_left,
            check_sidebar_right,
            bookmarks_submenu,
            bookmark_items: Vec::new(),
            empty_bookmarks_item: Some(empty_item),
            last_snapshot: None,
        }
    }

    /// Drain all pending native menu events without blocking.
    pub fn poll_commands(&self) -> Vec<MacMenuCommand> {
        let mut cmds = Vec::new();
        while let Ok(ev) = self.rx.try_recv() {
            if let Some(cmd) = MacMenuCommand::from_menu_id(ev.id()) {
                cmds.push(cmd);
            }
        }
        cmds
    }

    /// Synchronize enabled states, checkmarks, and the dynamic Bookmarks submenu.
    /// No-ops immediately if nothing changed since the previous frame.
    pub fn sync(&mut self, snapshot: MenuStateSnapshot) {
        if self.last_snapshot.as_ref() == Some(&snapshot) {
            return;
        }

        let bookmarks_changed = self
            .last_snapshot
            .as_ref()
            .is_none_or(|prev| prev.bookmarks != snapshot.bookmarks);

        self.item_save_text.set_enabled(snapshot.has_entry);
        self.item_save_source.set_enabled(snapshot.has_entry);
        self.item_close_tab.set_enabled(snapshot.can_close);
        self.item_close_other_tabs
            .set_enabled(snapshot.can_close_other_tabs);

        self.item_copy_text.set_enabled(snapshot.has_entry);
        self.item_copy_source.set_enabled(snapshot.has_entry);
        self.item_copy_line.set_enabled(snapshot.has_selected_line);

        self.item_nav_back.set_enabled(snapshot.can_back);
        self.item_nav_forward.set_enabled(snapshot.can_forward);
        self.item_nav_parent.set_enabled(snapshot.can_parent);
        self.item_nav_prev.set_enabled(snapshot.can_prev);
        self.item_nav_next.set_enabled(snapshot.can_next);
        self.item_nav_home.set_enabled(snapshot.has_active);

        self.item_find_in_entry.set_enabled(snapshot.has_active);
        self.item_find_next
            .set_enabled(snapshot.has_active && snapshot.has_find_query);
        self.item_find_prev
            .set_enabled(snapshot.has_active && snapshot.has_find_query);

        self.item_bookmark_add.set_enabled(snapshot.has_entry);
        self.item_detach.set_enabled(snapshot.has_active);
        self.item_attach_all.set_enabled(snapshot.has_detached);
        self.item_help_credits.set_enabled(snapshot.has_credits);

        self.check_sidebar.set_checked(snapshot.sidebar_visible);
        self.check_search_panel.set_checked(snapshot.search_open);
        self.check_classic_dos.set_checked(snapshot.classic_dos);
        self.check_sidebar_left
            .set_checked(snapshot.sidebar_side == SidebarSide::Left);
        self.check_sidebar_right
            .set_checked(snapshot.sidebar_side == SidebarSide::Right);

        if bookmarks_changed {
            for item in self.bookmark_items.drain(..) {
                let _ = self.bookmarks_submenu.remove(&item);
            }
            if let Some(empty) = self.empty_bookmarks_item.take() {
                let _ = self.bookmarks_submenu.remove(&empty);
            }

            if snapshot.bookmarks.is_empty() {
                let empty = MenuItem::new("No bookmarks yet", false, None);
                let _ = self.bookmarks_submenu.append(&empty);
                self.empty_bookmarks_item = Some(empty);
            } else {
                for (id, name, guide_title) in &snapshot.bookmarks {
                    let item = MenuItem::with_id(
                        format!("{ID_BOOKMARK_PREFIX}{id}"),
                        format!("{name} ({guide_title})"),
                        true,
                        None,
                    );
                    let _ = self.bookmarks_submenu.append(&item);
                    self.bookmark_items.push(item);
                }
            }
        }

        self.last_snapshot = Some(snapshot);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_static_and_dynamic_bookmark_menu_ids() {
        assert_eq!(
            MacMenuCommand::from_menu_id(&MenuId::new(ID_FILE_OPEN)),
            Some(MacMenuCommand::OpenGuide)
        );
        assert_eq!(
            MacMenuCommand::from_menu_id(&MenuId::new(ID_FILE_CLOSE_OTHER_TABS)),
            Some(MacMenuCommand::CloseOtherTabs)
        );
        assert_eq!(
            MacMenuCommand::from_menu_id(&MenuId::new(ID_PREFERENCES)),
            Some(MacMenuCommand::Preferences)
        );
        assert_eq!(
            MacMenuCommand::from_menu_id(&MenuId::new("bookmarks.item.42")),
            Some(MacMenuCommand::OpenBookmark(42))
        );
        assert_eq!(
            MacMenuCommand::from_menu_id(&MenuId::new("bookmarks.item.not_a_num")),
            None
        );
        assert_eq!(
            MacMenuCommand::from_menu_id(&MenuId::new("unknown.id")),
            None
        );
    }
}
