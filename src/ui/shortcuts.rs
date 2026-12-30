//! Cross-platform keyboard shortcut handling for main window and detached windows.
//!
//! Supports `less`/`vi`-style entry navigation, `/` in-entry search, keyboard-driven
//! Guide Menus (`m`/`F10`), See Also picker (`a`), horizontal scrolling, tab cycling,
//! and quick yank/credits/help actions — cleanly guarded when text inputs or modal
//! dialogs are active.

use egui::{Context, Key};

use crate::storage::{AppConfig, GuideInstanceId};
use crate::ui::AppAction;
use crate::ui::guide_view::GuideTabState;
use crate::ui::search_panel::GlobalSearchPanelState;

/// Handle global main-window keyboard shortcuts (file/sidebar/search/zoom/tab cycling).
///
/// On macOS, `Cmd+O`, `Cmd+B`, `Cmd+Shift+F`, `Cmd+W`, `Cmd+Option+W`, `Cmd+D`,
/// `Cmd+=`, `Cmd+-`, and `Cmd+0` are dispatched by the native `NSMenu` accelerators
/// in `macos_menu.rs`, so we skip them here to prevent double-triggering.
pub fn handle_global_shortcuts(
    ctx: &Context,
    config: &mut AppConfig,
    search_panel: &mut GlobalSearchPanelState,
    focused_tab: Option<&mut GuideTabState>,
    focused_id: Option<GuideInstanceId>,
    modal_open: bool,
    actions: &mut Vec<AppAction>,
) {
    let text_input_focused = ctx.egui_wants_keyboard_input();

    ctx.input(|i| {
        // Ctrl+Tab / Ctrl+Shift+Tab cycles tabs in the focused dock pane (all platforms).
        if i.modifiers.ctrl && !i.modifiers.command && i.key_pressed(Key::Tab) {
            actions.push(AppAction::CycleTab {
                forward: !i.modifiers.shift,
            });
        }

        #[cfg(not(target_os = "macos"))]
        {
            let cmd = i.modifiers.command;
            let shift = i.modifiers.shift;
            let alt = i.modifiers.alt;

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
                && !alt
                && i.key_pressed(Key::W)
                && let Some(id) = focused_id
            {
                actions.push(AppAction::CloseInstance(id));
            }
            if cmd
                && alt
                && !shift
                && i.key_pressed(Key::W)
                && let Some(id) = focused_id
            {
                actions.push(AppAction::CloseOtherTabs(id));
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
        }
    });

    #[cfg(target_os = "macos")]
    let _ = (search_panel, focused_id);

    if let Some(tab) = focused_tab {
        handle_guide_shortcuts(ctx, tab, config, text_input_focused, modal_open, actions);
    }
}

/// Handle navigation, popups, `vi`/`less` movement, and in-entry find shortcuts
/// for an active `GuideTabState` (shared between the main window and detached OS windows).
pub fn handle_guide_shortcuts(
    ctx: &Context,
    tab: &mut GuideTabState,
    config: &AppConfig,
    text_input_focused: bool,
    modal_open: bool,
    actions: &mut Vec<AppAction>,
) {
    if modal_open {
        return;
    }

    // If a Guide Menu or See Also popup is open, route keys exclusively to it.
    if tab.has_open_popup() {
        handle_popup_keys(ctx, tab, actions);
        return;
    }

    let mut dirty = false;

    ctx.input(|i| {
        let cmd = i.modifiers.command;
        let ctrl = i.modifiers.ctrl;
        let alt = i.modifiers.alt;
        let shift = i.modifiers.shift;
        let no_mods = !cmd && !ctrl && !alt && !shift;
        let shift_only = shift && !cmd && !ctrl && !alt;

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

        // Remaining shortcuts only fire when no text field has keyboard focus.
        if text_input_focused {
            return;
        }

        // Ctrl-modified navigation (safe on macOS since macOS menus use Cmd/Meta, not Ctrl)
        if ctrl && !alt && !shift {
            if i.key_pressed(Key::D) {
                tab.half_page_down();
                return;
            }
            if i.key_pressed(Key::U) {
                tab.half_page_up();
                return;
            }
            if i.key_pressed(Key::ArrowLeft) {
                if tab.go_previous() {
                    dirty = true;
                }
                return;
            }
            if i.key_pressed(Key::ArrowRight) {
                if tab.go_next() {
                    dirty = true;
                }
                return;
            }
        }

        if cmd && i.key_pressed(Key::Home) {
            if tab.go_home() {
                dirty = true;
            }
            return;
        }

        // Guide Menus (`m` / `F10`) & See Also (`a`)
        if i.key_pressed(Key::F10) || (no_mods && i.key_pressed(Key::M)) {
            tab.open_guide_menu();
            return;
        }
        if no_mods && i.key_pressed(Key::A) {
            tab.open_see_also();
            return;
        }

        // `/` opens & focuses inline current-entry search; `?` toggles shortcuts help
        if no_mods && i.key_pressed(Key::Slash) {
            tab.find.open = true;
            tab.find.request_focus = true;
            dirty = true;
            return;
        }
        if i.key_pressed(Key::Questionmark) || (shift_only && i.key_pressed(Key::Slash)) {
            actions.push(AppAction::ToggleAbout);
            return;
        }

        // `n` / `N` next/prev match in current entry (`less`/`vi` style)
        if no_mods && i.key_pressed(Key::N) && !tab.find.query.is_empty() {
            tab.find.open = true;
            tab.find_next(config.short_entry_prefer_bol);
            return;
        }
        if shift_only && i.key_pressed(Key::N) && !tab.find.query.is_empty() {
            tab.find.open = true;
            tab.find_prev(config.short_entry_prefer_bol);
            return;
        }

        // `vi`/`less` vertical & page movement
        if i.key_pressed(Key::ArrowDown) || (no_mods && i.key_pressed(Key::J)) {
            tab.move_selection(1);
        } else if i.key_pressed(Key::ArrowUp) || (no_mods && i.key_pressed(Key::K)) {
            tab.move_selection(-1);
        } else if i.key_pressed(Key::PageDown)
            || (no_mods && (i.key_pressed(Key::Space) || i.key_pressed(Key::F)))
        {
            tab.page_down();
        } else if i.key_pressed(Key::PageUp) || (no_mods && i.key_pressed(Key::B)) {
            tab.page_up();
        } else if no_mods && i.key_pressed(Key::D) {
            tab.half_page_down();
        } else if no_mods && i.key_pressed(Key::U) {
            tab.half_page_up();
        } else if i.key_pressed(Key::Home) || (no_mods && i.key_pressed(Key::G)) {
            tab.select_first_line();
        } else if i.key_pressed(Key::End) || (shift_only && i.key_pressed(Key::G)) {
            tab.select_last_line();
        }
        // Horizontal scrolling (`h`/`l`/`Left`/`Right`/`0`)
        else if i.key_pressed(Key::ArrowLeft) || (no_mods && i.key_pressed(Key::H)) {
            tab.scroll_horizontal(-60.0);
        } else if i.key_pressed(Key::ArrowRight) || (no_mods && i.key_pressed(Key::L)) {
            tab.scroll_horizontal(60.0);
        } else if no_mods && i.key_pressed(Key::Num0) {
            tab.scroll_to_left_edge();
        }
        // History Back/Forward (`H`/`L`)
        else if shift_only && i.key_pressed(Key::H) {
            if tab.go_back() {
                dirty = true;
            }
        } else if shift_only && i.key_pressed(Key::L) {
            if tab.go_forward() {
                dirty = true;
            }
        }
        // Previous / Next entry (`[` / `p` / `]`)
        else if (no_mods && (i.key_pressed(Key::OpenBracket) || i.key_pressed(Key::P)))
            || (!cmd && !ctrl && !alt && i.key_pressed(Key::OpenBracket))
        {
            if tab.go_previous() {
                dirty = true;
            }
        } else if !cmd && !ctrl && !alt && i.key_pressed(Key::CloseBracket) {
            if tab.go_next() {
                dirty = true;
            }
        }
        // Esc / Backspace / `q`: close find bar first, otherwise Up to Parent
        else if i.key_pressed(Key::Escape) || (no_mods && i.key_pressed(Key::Q)) {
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
        }
        // Activate Short-entry link
        else if i.key_pressed(Key::Enter) && tab.activate_selected_line() {
            dirty = true;
        }
        // Quick utilities: `y` yank line/entry, `Y` yank whole entry, `i` guide credits
        else if no_mods && i.key_pressed(Key::Y) {
            if let Some(entry) = &tab.current_entry {
                if let Some(line) = tab.selected_line.and_then(|idx| entry.lines.get(idx)) {
                    actions.push(AppAction::CopyToClipboard {
                        text: line.plain.clone(),
                        label: "Copied line to clipboard".into(),
                    });
                } else {
                    actions.push(AppAction::CopyToClipboard {
                        text: entry.plain_text(),
                        label: "Copied entry text to clipboard".into(),
                    });
                }
            }
        } else if shift_only && i.key_pressed(Key::Y) {
            if let Some(entry) = &tab.current_entry {
                actions.push(AppAction::CopyToClipboard {
                    text: entry.plain_text(),
                    label: "Copied entry text to clipboard".into(),
                });
            }
        } else if no_mods
            && i.key_pressed(Key::I)
            && let Some(credits) = tab.credits()
        {
            actions.push(AppAction::ShowCredits(credits));
        }
    });

    if dirty {
        actions.push(AppAction::MarkDirty);
    }
}

/// Route keyboard navigation exclusively to an open Guide Menu or See Also popup.
fn handle_popup_keys(ctx: &Context, tab: &mut GuideTabState, actions: &mut Vec<AppAction>) {
    let mut dirty = false;

    ctx.input(|i| {
        let no_mods =
            !i.modifiers.command && !i.modifiers.ctrl && !i.modifiers.alt && !i.modifiers.shift;

        if i.key_pressed(Key::Escape)
            || (tab.menu_nav.is_some()
                && (i.key_pressed(Key::F10) || (no_mods && i.key_pressed(Key::M))))
            || (tab.see_also_nav.is_some() && no_mods && i.key_pressed(Key::A))
            || (no_mods && i.key_pressed(Key::Q))
        {
            tab.close_popups();
            return;
        }

        if tab.menu_nav.is_some() {
            if i.key_pressed(Key::ArrowLeft) || (no_mods && i.key_pressed(Key::H)) {
                tab.shift_guide_menu(-1);
                return;
            }
            if i.key_pressed(Key::ArrowRight) || (no_mods && i.key_pressed(Key::L)) {
                tab.shift_guide_menu(1);
                return;
            }
            if i.key_pressed(Key::ArrowDown) || (no_mods && i.key_pressed(Key::J)) {
                tab.move_guide_menu_item(1);
                return;
            }
            if i.key_pressed(Key::ArrowUp) || (no_mods && i.key_pressed(Key::K)) {
                tab.move_guide_menu_item(-1);
                return;
            }
            if i.key_pressed(Key::Home) || (no_mods && i.key_pressed(Key::G)) {
                if let Some(nav) = &mut tab.menu_nav {
                    nav.item_index = 0;
                    tab.popup_scroll_to_selected = true;
                }
                return;
            }
            if i.key_pressed(Key::End) || (i.modifiers.shift && i.key_pressed(Key::G)) {
                if let Some(menu_index) = tab.menu_nav.map(|nav| nav.menu_index) {
                    let count = tab.navigable_menu_links(menu_index).len();
                    if count > 0
                        && let Some(nav) = &mut tab.menu_nav
                    {
                        nav.item_index = count - 1;
                        tab.popup_scroll_to_selected = true;
                    }
                }
                return;
            }
            if i.key_pressed(Key::Enter) || i.key_pressed(Key::Space) {
                if tab.activate_guide_menu_item(None) {
                    dirty = true;
                }
                return;
            }
            if no_mods
                && let Some(num) = pressed_digit_1_to_9(i)
                && tab.activate_guide_menu_item(Some(num))
            {
                dirty = true;
            }
        } else if tab.see_also_nav.is_some() {
            if i.key_pressed(Key::ArrowDown) || (no_mods && i.key_pressed(Key::J)) {
                tab.move_see_also_item(1);
                return;
            }
            if i.key_pressed(Key::ArrowUp) || (no_mods && i.key_pressed(Key::K)) {
                tab.move_see_also_item(-1);
                return;
            }
            if i.key_pressed(Key::Home) || (no_mods && i.key_pressed(Key::G)) {
                tab.see_also_nav = Some(0);
                tab.popup_scroll_to_selected = true;
                return;
            }
            if i.key_pressed(Key::End) || (i.modifiers.shift && i.key_pressed(Key::G)) {
                if let Some(count) = tab.current_entry.as_ref().map(|e| e.see_also.len())
                    && count > 0
                {
                    tab.see_also_nav = Some(count - 1);
                    tab.popup_scroll_to_selected = true;
                }
                return;
            }
            if i.key_pressed(Key::Enter) || i.key_pressed(Key::Space) {
                if tab.activate_see_also_item(None) {
                    dirty = true;
                }
                return;
            }
            if no_mods
                && let Some(num) = pressed_digit_1_to_9(i)
                && tab.activate_see_also_item(Some(num))
            {
                dirty = true;
            }
        }
    });

    if dirty {
        actions.push(AppAction::MarkDirty);
    }
}

/// Returns `Some(0..9)` if digit keys `1`..`9` were pressed this frame.
fn pressed_digit_1_to_9(input: &egui::InputState) -> Option<usize> {
    const DIGITS: [Key; 9] = [
        Key::Num1,
        Key::Num2,
        Key::Num3,
        Key::Num4,
        Key::Num5,
        Key::Num6,
        Key::Num7,
        Key::Num8,
        Key::Num9,
    ];
    DIGITS.iter().position(|&k| input.key_pressed(k))
}
