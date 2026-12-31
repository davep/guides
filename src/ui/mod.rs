//! GUI views, widgets, docking integration, dialogs, and keyboard shortcuts.

pub mod dialogs;
pub mod dock;
pub mod guide_view;
#[cfg(target_os = "macos")]
pub mod macos_menu;
#[cfg(target_os = "macos")]
pub mod macos_open_files;
pub mod search_panel;
pub mod shortcuts;
pub mod sidebar;

use std::path::{Path, PathBuf};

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
    /// Open the OS file manager with the specified file selected/highlighted.
    RevealInFileManager(PathBuf),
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

/// Platform-appropriate caption for the button that reveals a file in the OS file manager.
pub fn reveal_in_file_manager_label() -> &'static str {
    if cfg!(target_os = "macos") {
        "Show in Finder"
    } else if cfg!(target_os = "windows") {
        "Show in Explorer"
    } else {
        "Show in File Manager"
    }
}

/// Open the OS file manager and highlight/select `path` (falling back to opening the
/// containing folder on Linux environments without `org.freedesktop.FileManager1`).
pub fn reveal_in_file_manager(path: &Path) -> Result<(), String> {
    let abs_path = std::path::absolute(path).map_err(|err| err.to_string())?;
    if !abs_path.exists() {
        return Err("File no longer exists on disk".to_string());
    }
    spawn_reveal_command(&abs_path)
}

#[cfg(target_os = "macos")]
fn spawn_reveal_command(abs_path: &Path) -> Result<(), String> {
    std::process::Command::new("open")
        .arg("-R")
        .arg(abs_path)
        .spawn()
        .map(|_| ())
        .map_err(|err| err.to_string())
}

#[cfg(target_os = "windows")]
fn spawn_reveal_command(abs_path: &Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;

    let path_str = abs_path.to_string_lossy();
    let clean = if let Some(unc) = path_str.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{unc}")
    } else if let Some(stripped) = path_str.strip_prefix(r"\\?\") {
        stripped.to_string()
    } else {
        path_str.into_owned()
    };
    let mut arg = std::ffi::OsString::from("/select,\"");
    arg.push(clean);
    arg.push("\"");
    std::process::Command::new("explorer.exe")
        .raw_arg(arg)
        .spawn()
        .map(|_| ())
        .map_err(|err| err.to_string())
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn spawn_reveal_command(abs_path: &Path) -> Result<(), String> {
    use std::os::unix::ffi::OsStrExt;
    use std::process::{Command, Stdio};

    let uri = encode_file_uri_bytes(abs_path.as_os_str().as_bytes());
    let parent = abs_path.parent().map(Path::to_path_buf);

    std::thread::spawn(move || {
        let dbus_ok = Command::new("dbus-send")
            .args([
                "--session",
                "--print-reply",
                "--reply-timeout=2000",
                "--dest=org.freedesktop.FileManager1",
                "/org/freedesktop/FileManager1",
                "org.freedesktop.FileManager1.ShowItems",
                &format!("array:string:{uri}"),
                "string:",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success());

        if dbus_ok {
            return;
        }

        let gdbus_ok = Command::new("gdbus")
            .args([
                "call",
                "--session",
                "--timeout",
                "2",
                "--dest",
                "org.freedesktop.FileManager1",
                "--object-path",
                "/org/freedesktop/FileManager1",
                "--method",
                "org.freedesktop.FileManager1.ShowItems",
                &format!("['{uri}']"),
                "",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success());

        if gdbus_ok {
            return;
        }

        if let Some(dir) = parent {
            let _ = Command::new("xdg-open")
                .arg(dir)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn();
        }
    });

    Ok(())
}

/// Percent-encode an absolute POSIX path's raw bytes into an RFC 8089 `file://` URI,
/// encoding spaces, commas, quotes, `#`, `?`, `%`, and non-ASCII bytes so the URI is
/// safe for both `dbus-send` and `gdbus`.
#[cfg(any(not(any(target_os = "macos", target_os = "windows")), test))]
fn encode_file_uri_bytes(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let mut out = String::with_capacity("file://".len() + bytes.len());
    out.push_str("file://");
    for &b in bytes {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~' | b'/') {
            out.push(b as char);
        } else {
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_file_uri_safely_for_dbus() {
        assert_eq!(
            encode_file_uri_bytes(b"/home/dave/My Guides/clipper, 5.2 #1.ng"),
            "file:///home/dave/My%20Guides/clipper%2C%205.2%20%231.ng"
        );
        assert_eq!(
            encode_file_uri_bytes(b"/tmp/plain_name-1.0~a.ng"),
            "file:///tmp/plain_name-1.0~a.ng"
        );
    }

    #[test]
    fn reveal_label_matches_current_platform() {
        let label = reveal_in_file_manager_label();
        #[cfg(target_os = "macos")]
        assert_eq!(label, "Show in Finder");
        #[cfg(target_os = "windows")]
        assert_eq!(label, "Show in Explorer");
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        assert_eq!(label, "Show in File Manager");
    }

    #[test]
    fn reveal_missing_file_returns_error() {
        let err = reveal_in_file_manager(Path::new("/nonexistent/path/to/missing_guide.ng"))
            .expect_err("missing path should error");
        assert!(err.contains("no longer exists"));
    }
}
