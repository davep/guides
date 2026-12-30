//! GUI views, widgets, docking integration, dialogs, and keyboard shortcuts.

pub mod dialogs;
pub mod dock;
pub mod guide_view;
#[cfg(target_os = "macos")]
pub mod macos_menu;
pub mod search_panel;
pub mod shortcuts;
pub mod sidebar;

use std::path::PathBuf;

use crate::guide_engine::GuideCredits;
use crate::storage::GuideInstanceId;

/// Deferred actions produced during UI rendering and applied centrally in `GuidesApp`.
#[derive(Debug, Clone)]
pub enum AppAction {
    /// Open a guide file via native OS file dialog.
    BrowseOpenGuide,
    /// Add one or more `.ng` files to the Guide Directory via file dialog.
    BrowseAddDirectoryFiles,
    /// Recursively scan a folder and add valid `.ng` files to the Guide Directory.
    BrowseAddDirectoryFolder,
    /// Open a guide path in an existing matching tab (or a new tab if not open).
    OpenGuide {
        path: PathBuf,
        offset: Option<u64>,
        line: Option<usize>,
        force_new_tab: bool,
    },
    /// Open a guide directly into a new detached native OS window.
    OpenGuideInNewWindow {
        path: PathBuf,
        offset: Option<u64>,
        line: Option<usize>,
    },
    /// Duplicate an open guide instance into a new tab at the same entry.
    DuplicateInstance(GuideInstanceId),
    /// Detach a docked tab into its own native OS window.
    DetachToWindow(GuideInstanceId),
    /// Re-attach a detached OS window back into the main window's dock.
    AttachToMainWindow(GuideInstanceId),
    /// Close a guide tab or detached window.
    CloseInstance(GuideInstanceId),
    /// Close all docked tabs in the main window except the specified tab.
    CloseOtherTabs(GuideInstanceId),
    /// Prompt the user to locate a moved/missing guide file for an existing tab.
    LocateMissingGuide(GuideInstanceId),
    /// Retry opening a failed guide instance.
    RetryLoadGuide(GuideInstanceId),
    /// Mark an instance as the most recently focused guide (for global menus/search).
    FocusInstance(GuideInstanceId),
    /// Remove a guide from the Guide Directory.
    RemoveFromDirectory(PathBuf),
    /// Prune missing guide files from the Guide Directory.
    PruneDirectory,
    /// Show the Guide Credits / Info dialog for a guide.
    ShowCredits(GuideCredits),
    /// Show the Guide Credits dialog by reading metadata from a path.
    ShowCreditsForPath(PathBuf),
    /// Open the "Add Bookmark" dialog pre-filled for the given guide instance.
    PromptAddBookmark(GuideInstanceId),
    /// Open the "Rename Bookmark" dialog for an existing bookmark ID.
    PromptRenameBookmark(u64),
    /// Delete a bookmark by ID.
    DeleteBookmark(u64),
    /// Copy text to the OS clipboard and show a brief status toast.
    CopyToClipboard {
        text: String,
        label: String,
    },
    /// Save entry plain text or raw NG source to disk via Save dialog.
    SaveEntryToFile {
        suggested_name: String,
        content: String,
        is_source: bool,
    },
    /// Trigger or stop a global search.
    StartGlobalSearch,
    StopGlobalSearch,
    ClearGlobalSearch,
    /// Cycle to the next or previous tab in the focused dock pane.
    CycleTab {
        forward: bool,
    },
    /// Toggle the About & Keyboard Shortcuts dialog.
    ToggleAbout,
    /// Mark persistent state dirty so it will be autosaved.
    MarkDirty,
    /// Re-apply font / visual theme settings immediately.
    ApplyAppearance,
}
