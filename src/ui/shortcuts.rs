//! Cross-platform keyboard shortcut handling for main window and detached windows.

use egui::{Context, Key};

use crate::storage::{AppConfig, GuideInstanceId};
use crate::ui::AppAction;
use crate::ui::guide_view::GuideTabState;
use crate::ui::search_panel::GlobalSearchPanelState;

/// Handle global main-window keyboard shortcuts (file/sidebar/search/zoom).
///
/// On macOS, `Cmd+O`, `Cmd+B`, `Cmd+Shift+F`, `Cmd+W`, `Cmd+D`, `Cmd+=`, `Cmd+-`,
/// and `Cmd+0` are dispatched by the native `NSMenu` accelerators in `macos_menu.rs`,
/// so we skip them here to prevent double-triggering.
pub fn handle_global_shortcuts(
    ctx: &Context,
    config: &mut AppConfig,
    search_panel: &mut GlobalSearchPanelState,
    focused_tab: Option<&mut GuideTabState>,
    focused_id: Option<GuideInstanceId>,
    actions: &mut Vec<AppAction>,
) {
    let text_input_focused = ctx.egui_wants_keyboard_input();

    #[cfg(not(target_os = "macos"))]
    ctx.input(|i| {
        let cmd = i.modifiers.command;
        let shift = i.modifiers.shift;

        if cmd && !shift && i.key_pressed(Key::O) {
            actions.push(AppAction::BrowseOpenGuide);
        }
        if cmd && !shift && i.key_pressed(Key::B) {
            config.sidebar_visible = !config.sidebar_visible;
            actions.push(AppAction::MarkDirty);
        }
        if cmd && shift && i.key_pressed(Key::F) {
            search_panel.open = true;
            search_panel.request_focus = true;
            actions.push(AppAction::MarkDirty);
        }
        if cmd
            && !shift
            && i.key_pressed(Key::W)
            && let Some(id) = focused_id
        {
            actions.push(AppAction::CloseInstance(id));
        }
        if cmd
            && !shift
            && i.key_pressed(Key::D)
            && let Some(id) = focused_id
        {
            actions.push(AppAction::PromptAddBookmark(id));
        }
        if cmd && (i.key_pressed(Key::Plus) || i.key_pressed(Key::Equals)) {
            config.font_size = (config.font_size + 1.0).min(28.0);
            actions.push(AppAction::MarkDirty);
        }
        if cmd && i.key_pressed(Key::Minus) {
            config.font_size = (config.font_size - 1.0).max(10.0);
            actions.push(AppAction::MarkDirty);
        }
        if cmd && i.key_pressed(Key::Num0) {
            config.font_size = 14.0;
            actions.push(AppAction::MarkDirty);
        }
    });

    #[cfg(target_os = "macos")]
    let _ = (search_panel, focused_id);

    if let Some(tab) = focused_tab {
        handle_guide_shortcuts(ctx, tab, config, text_input_focused, actions);
    }
}

/// Handle navigation and in-entry find shortcuts for an active `GuideTabState`
/// (shared between the main window and detached OS windows).
pub fn handle_guide_shortcuts(
    ctx: &Context,
    tab: &mut GuideTabState,
    config: &AppConfig,
    text_input_focused: bool,
    actions: &mut Vec<AppAction>,
) {
    let mut dirty = false;

    ctx.input(|i| {
        let cmd = i.modifiers.command;
        let alt = i.modifiers.alt;
        let shift = i.modifiers.shift;

        // Cmd/Ctrl+F opens and focuses inline entry find bar (handled by NSMenu on macOS).
        #[cfg(not(target_os = "macos"))]
        if cmd && !shift && i.key_pressed(Key::F) {
            tab.find.open = true;
            tab.find.request_focus = true;
            dirty = true;
            return;
        }

        // F3 (all platforms) and Ctrl+G (non-macOS; Cmd+G is on NSMenu on macOS) cycle matches.
        let find_cycle =
            i.key_pressed(Key::F3) || (!cfg!(target_os = "macos") && cmd && i.key_pressed(Key::G));
        if find_cycle && !tab.find.query.is_empty() {
            tab.find.open = true;
            if shift {
                tab.find_prev(config.short_entry_prefer_bol);
            } else {
                tab.find_next(config.short_entry_prefer_bol);
            }
            return;
        }

        // History navigation: Alt+Left/Right (all platforms), Cmd+[/] & Alt+Up (non-macOS; on NSMenu on macOS).
        let go_back = (alt && i.key_pressed(Key::ArrowLeft))
            || (!cfg!(target_os = "macos") && cmd && i.key_pressed(Key::OpenBracket));
        if go_back {
            if tab.go_back() {
                dirty = true;
            }
            return;
        }
        let go_forward = (alt && i.key_pressed(Key::ArrowRight))
            || (!cfg!(target_os = "macos") && cmd && i.key_pressed(Key::CloseBracket));
        if go_forward {
            if tab.go_forward() {
                dirty = true;
            }
            return;
        }
        if !cfg!(target_os = "macos") && alt && i.key_pressed(Key::ArrowUp) {
            if tab.go_parent() {
                dirty = true;
            }
            return;
        }

        // Remaining single-key shortcuts only fire when not typing in a text box.
        if text_input_focused {
            return;
        }

        if i.key_pressed(Key::Escape) {
            if tab.find.open {
                tab.find.open = false;
                dirty = true;
            } else if tab.go_parent() {
                dirty = true;
            }
        } else if i.key_pressed(Key::Backspace) {
            if tab.go_parent() {
                dirty = true;
            }
        } else if i.key_pressed(Key::OpenBracket) {
            if tab.go_previous() {
                dirty = true;
            }
        } else if i.key_pressed(Key::CloseBracket) {
            if tab.go_next() {
                dirty = true;
            }
        } else if cmd && i.key_pressed(Key::Home) {
            if tab.go_home() {
                dirty = true;
            }
        } else if i.key_pressed(Key::Home) {
            tab.select_first_line();
        } else if i.key_pressed(Key::End) {
            tab.select_last_line();
        } else if i.key_pressed(Key::PageUp) {
            tab.page_up();
        } else if i.key_pressed(Key::PageDown) {
            tab.page_down();
        } else if i.key_pressed(Key::ArrowUp) {
            tab.move_selection(-1);
        } else if i.key_pressed(Key::ArrowDown) {
            tab.move_selection(1);
        } else if i.key_pressed(Key::Enter) && tab.activate_selected_line() {
            dirty = true;
        }
    });

    if dirty {
        actions.push(AppAction::MarkDirty);
    }
}
