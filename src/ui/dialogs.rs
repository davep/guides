//! Modal & auxiliary dialogs: Guide Credits, Preferences (theme, classic DOS view,
//! editable 16-colour DOS palette, monospace font picker), Add/Rename Bookmark, and About.

use std::path::PathBuf;

use egui::{
    CentralPanel, Context, Frame, Grid, Key, Layout, Margin, Panel, Pos2, Rect, RichText,
    ScrollArea, Ui, Vec2, ViewportBuilder, ViewportClass, ViewportCommand, ViewportId, Window,
};

use crate::guide_engine::GuideCredits;
use crate::render::fonts::GUIDE_FONT_FAMILY;
use crate::render::palette::{DOS_COLOUR_NAMES, ModernEntryColours, ThemeMode};
use crate::render::{FontCatalog, paint_text_edit_focus_ring};
use crate::storage::{AppConfig, BookmarkStore, SidebarSide};
use crate::ui::{AppAction, reveal_in_file_manager_label};

/// State for the Add / Rename Bookmark dialog.
#[derive(Debug, Clone)]
pub enum BookmarkDialogMode {
    Add {
        name: String,
        guide_path: PathBuf,
        guide_title: String,
        entry_offset: u64,
        line_index: Option<usize>,
    },
    Rename {
        id: u64,
        name: String,
    },
}

const CREDITS_DEFAULT_SIZE: Vec2 = egui::vec2(600.0, 385.0);
const CREDITS_MIN_SIZE: Vec2 = egui::vec2(420.0, 280.0);
const PREFERENCES_DEFAULT_SIZE: Vec2 = egui::vec2(580.0, 560.0);
const PREFERENCES_MIN_SIZE: Vec2 = egui::vec2(480.0, 380.0);
const ABOUT_DEFAULT_SIZE: Vec2 = egui::vec2(600.0, 580.0);
const ABOUT_MIN_SIZE: Vec2 = egui::vec2(580.0, 400.0);
const LEGAL_NOTICE_DEFAULT_SIZE: Vec2 = egui::vec2(460.0, 210.0);
const LEGAL_NOTICE_MIN_SIZE: Vec2 = egui::vec2(380.0, 180.0);
const GNU_LICENSES_URL: &str = "https://www.gnu.org/licenses/";

/// Legal notice variant shown in the reusable Licence / Warranty dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LegalNoticeKind {
    Licence,
    Warranty,
}

impl LegalNoticeKind {
    pub fn title(self) -> &'static str {
        match self {
            Self::Licence => "Licence",
            Self::Warranty => "Warranty",
        }
    }

    pub fn body(self) -> &'static str {
        match self {
            Self::Licence => {
                "This program is free software: you can redistribute it and/or modify it under \
                 the terms of the GNU General Public License as published by the Free Software \
                 Foundation, either version 3 of the License, or (at your option) any later \
                 version."
            }
            Self::Warranty => {
                "This program is distributed in the hope that it will be useful, but WITHOUT ANY \
                 WARRANTY; without even the implied warranty of MERCHANTABILITY or FITNESS FOR A \
                 PARTICULAR PURPOSE.  See the GNU General Public License for more details."
            }
        }
    }
}

/// Stable viewport ID for the free-floating native Guide Credits window.
pub fn credits_viewport_id() -> ViewportId {
    ViewportId::from_hash_of("guides_credits_window")
}

/// Stable viewport ID for the free-floating native Preferences window.
pub fn preferences_viewport_id() -> ViewportId {
    ViewportId::from_hash_of("guides_preferences_window")
}

/// Stable viewport ID for the free-floating native "About Guides" window.
pub fn about_viewport_id() -> ViewportId {
    ViewportId::from_hash_of("guides_about_window")
}

/// Stable viewport ID for the reusable free-floating Licence / Warranty dialog.
pub fn legal_notice_viewport_id() -> ViewportId {
    ViewportId::from_hash_of("guides_legal_notice_window")
}

/// Active dialog windows tracked by `GuidesApp`.
#[derive(Default)]
pub struct DialogState {
    pub credits: Option<GuideCredits>,
    pub credits_focused: bool,
    credits_initial_pos: Option<Pos2>,
    pub preferences_open: bool,
    pub preferences_focused: bool,
    preferences_initial_pos: Option<Pos2>,
    pub bookmark: Option<BookmarkDialogMode>,
    pub about_open: bool,
    pub about_focused: bool,
    about_initial_pos: Option<Pos2>,
    about_last_outer_rect: Option<Rect>,
    pub legal_notice: Option<LegalNoticeKind>,
    pub legal_notice_focused: bool,
    legal_notice_initial_pos: Option<Pos2>,
    app_icon_texture: Option<egui::TextureHandle>,
}

impl DialogState {
    /// True if any in-window modal/auxiliary dialog is currently open.
    ///
    /// Free-floating non-modal windows (Guide Credits, Preferences, About,
    /// Licence/Warranty) are intentionally excluded so users can keep them open beside
    /// a guide and interact with guides live.
    pub fn any_open(&self) -> bool {
        self.bookmark.is_some()
    }

    /// Close the topmost open in-window dialog on `Esc`. Returns `true` if a dialog was closed.
    pub fn close_topmost(&mut self) -> bool {
        if self.bookmark.is_some() {
            self.bookmark = None;
            return true;
        }
        false
    }

    /// True if a free-floating auxiliary dialog window (Guide Credits, Preferences,
    /// About, or Licence/Warranty) is focused.
    pub fn has_focused_auxiliary_window(&self) -> bool {
        (self.legal_notice.is_some() && self.legal_notice_focused)
            || (self.credits.is_some() && self.credits_focused)
            || (self.preferences_open && self.preferences_focused)
            || (self.about_open && self.about_focused)
    }

    /// Close whichever free-floating auxiliary dialog window currently has focus.
    /// Returns `true` if an auxiliary window was closed.
    pub fn close_focused_auxiliary_window(&mut self) -> bool {
        if self.legal_notice.is_some() && self.legal_notice_focused {
            self.close_legal_notice();
            return true;
        }
        if self.credits.is_some() && self.credits_focused {
            self.close_credits();
            return true;
        }
        if self.preferences_open && self.preferences_focused {
            self.close_preferences();
            return true;
        }
        if self.about_open && self.about_focused {
            self.close_about();
            return true;
        }
        false
    }

    /// Open the free-floating Preferences window (centered over the active guide window),
    /// or raise and focus it if it is already open.
    pub fn open_preferences(&mut self, ctx: &Context) {
        if self.preferences_open {
            ctx.send_viewport_cmd_to(preferences_viewport_id(), ViewportCommand::Focus);
            ctx.request_repaint();
            return;
        }
        self.preferences_initial_pos = focused_guide_viewport_outer_rect(ctx)
            .map(|outer| centered_window_position(outer, PREFERENCES_DEFAULT_SIZE));
        self.preferences_open = true;
        self.preferences_focused = false;
        ctx.request_repaint();
    }

    /// Close the free-floating Preferences window and reset its transient viewport state.
    pub fn close_preferences(&mut self) {
        self.preferences_open = false;
        self.preferences_focused = false;
        self.preferences_initial_pos = None;
    }

    /// Open the free-floating Guide Credits window (centered over the active guide window),
    /// or update its contents/title and raise & focus it if it is already open.
    pub fn open_credits(&mut self, ctx: &Context, credits: GuideCredits) {
        let title = credits_window_title(&credits);
        if self.credits.is_some() {
            self.credits = Some(credits);
            ctx.send_viewport_cmd_to(credits_viewport_id(), ViewportCommand::Title(title));
            ctx.send_viewport_cmd_to(credits_viewport_id(), ViewportCommand::Focus);
            ctx.request_repaint();
            return;
        }
        self.credits_initial_pos = focused_guide_viewport_outer_rect(ctx)
            .map(|outer| centered_window_position(outer, CREDITS_DEFAULT_SIZE));
        self.credits = Some(credits);
        self.credits_focused = false;
        ctx.request_repaint();
    }

    /// Close the free-floating Guide Credits window and reset its transient viewport state.
    pub fn close_credits(&mut self) {
        self.credits = None;
        self.credits_focused = false;
        self.credits_initial_pos = None;
    }

    /// Open the free-floating About window (centered over the parent viewport),
    /// or raise and focus it if it is already open.
    pub fn open_about(&mut self, ctx: &Context) {
        if self.about_open {
            ctx.send_viewport_cmd_to(about_viewport_id(), ViewportCommand::Focus);
            return;
        }
        self.about_initial_pos = ctx
            .input(|i| i.viewport().outer_rect)
            .map(|outer| centered_window_position(outer, ABOUT_DEFAULT_SIZE));
        self.about_open = true;
        self.about_focused = false;
    }

    /// Close the free-floating About window and reset its transient viewport state.
    pub fn close_about(&mut self) {
        self.about_open = false;
        self.about_focused = false;
        self.about_initial_pos = None;
        self.about_last_outer_rect = None;
    }

    /// Toggle the free-floating About window open or closed.
    pub fn toggle_about(&mut self, ctx: &Context) {
        if self.about_open {
            self.close_about();
        } else {
            self.open_about(ctx);
        }
    }

    /// Open (or switch & refocus) the reusable free-floating Licence / Warranty dialog.
    pub fn open_legal_notice(&mut self, ctx: &Context, kind: LegalNoticeKind) {
        if self.legal_notice.is_some() {
            self.legal_notice = Some(kind);
            ctx.send_viewport_cmd_to(legal_notice_viewport_id(), ViewportCommand::Focus);
            return;
        }
        let anchor_rect = self
            .about_last_outer_rect
            .or_else(|| ctx.input(|i| i.viewport().outer_rect));
        self.legal_notice_initial_pos =
            anchor_rect.map(|outer| centered_window_position(outer, LEGAL_NOTICE_DEFAULT_SIZE));
        self.legal_notice = Some(kind);
        self.legal_notice_focused = false;
    }

    /// Close the free-floating Licence / Warranty dialog and reset its transient viewport state.
    pub fn close_legal_notice(&mut self) {
        self.legal_notice = None;
        self.legal_notice_focused = false;
        self.legal_notice_initial_pos = None;
    }
}

fn credits_window_title(credits: &GuideCredits) -> String {
    format!("Guide Credits — {}", credits.display_title())
}

fn focused_guide_viewport_outer_rect(ctx: &Context) -> Option<Rect> {
    let aux_ids = [
        about_viewport_id(),
        legal_notice_viewport_id(),
        credits_viewport_id(),
        preferences_viewport_id(),
    ];
    ctx.input(|i| {
        i.raw
            .viewports
            .iter()
            .find(|(id, info)| !aux_ids.contains(id) && info.focused == Some(true))
            .and_then(|(_, info)| info.outer_rect)
            .or_else(|| i.viewport().outer_rect)
    })
}

fn centered_window_position(parent_outer: Rect, child_size: Vec2) -> Pos2 {
    egui::pos2(
        parent_outer.center().x - child_size.x * 0.5,
        parent_outer.center().y - child_size.y * 0.5,
    )
}

/// Render all open dialogs on top of the main viewport.
pub fn show_dialogs(
    ctx: &Context,
    dialogs: &mut DialogState,
    config: &mut AppConfig,
    bookmarks: &mut BookmarkStore,
    font_catalog: &FontCatalog,
    actions: &mut Vec<AppAction>,
) {
    show_credits_dialog(ctx, dialogs, actions);
    show_preferences_dialog(ctx, dialogs, config, font_catalog, actions);
    show_bookmark_dialog(ctx, &mut dialogs.bookmark, bookmarks, actions);
    show_about_dialog(ctx, dialogs);
    show_legal_notice_dialog(ctx, dialogs);
}

enum CreditsFooterAction {
    None,
    Copy,
    RevealFile,
    Close,
}

fn show_credits_dialog(ctx: &Context, dialogs: &mut DialogState, actions: &mut Vec<AppAction>) {
    let Some(credits) = dialogs.credits.clone() else {
        dialogs.credits_focused = false;
        return;
    };

    let mut builder = ViewportBuilder::default()
        .with_app_id(crate::icon::APP_ID)
        .with_title(credits_window_title(&credits))
        .with_inner_size(CREDITS_DEFAULT_SIZE)
        .with_min_inner_size(CREDITS_MIN_SIZE)
        .with_minimize_button(false)
        .with_maximize_button(false)
        .with_resizable(true)
        .with_taskbar(false)
        .with_window_type(egui::X11WindowType::Dialog);

    if let Some(pos) = dialogs.credits_initial_pos {
        builder = builder.with_position(pos);
    }

    let can_reveal = credits.file_size.is_some();
    let mut should_close = false;
    let mut is_focused = false;
    let mut copy_requested = false;
    let mut reveal_requested = false;

    ctx.show_viewport_immediate(credits_viewport_id(), builder, |ui, class| {
        let credits_ctx = ui.ctx().clone();

        if credits_ctx.input(|i| i.viewport().close_requested()) {
            should_close = true;
            return;
        }

        is_focused = credits_ctx.input(|i| i.viewport().focused == Some(true));

        let dismiss_key = credits_ctx.input(|i| {
            let cmd = i.modifiers.command;
            let ctrl = i.modifiers.ctrl;
            let alt = i.modifiers.alt;
            let shift = i.modifiers.shift;
            let no_mods = !cmd && !ctrl && !alt && !shift;

            let close_shortcut =
                !cfg!(target_os = "macos") && cmd && !alt && !shift && i.key_pressed(Key::W);

            i.key_pressed(Key::Escape)
                || (no_mods && (i.key_pressed(Key::Q) || i.key_pressed(Key::I)))
                || close_shortcut
        });

        if dismiss_key {
            should_close = true;
            return;
        }

        if class == ViewportClass::EmbeddedWindow {
            ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    show_credits_body(ui, &credits);
                });
            ui.add_space(8.0);
            ui.separator();
            match show_credits_footer(ui, can_reveal) {
                CreditsFooterAction::None => {}
                CreditsFooterAction::Copy => copy_requested = true,
                CreditsFooterAction::RevealFile => reveal_requested = true,
                CreditsFooterAction::Close => should_close = true,
            }
        } else {
            Panel::bottom("credits_dialog_footer")
                .frame(Frame::side_top_panel(ui.style()).inner_margin(Margin::symmetric(16, 10)))
                .show(ui, |ui| match show_credits_footer(ui, can_reveal) {
                    CreditsFooterAction::None => {}
                    CreditsFooterAction::Copy => copy_requested = true,
                    CreditsFooterAction::RevealFile => reveal_requested = true,
                    CreditsFooterAction::Close => should_close = true,
                });

            CentralPanel::default()
                .frame(Frame::central_panel(ui.style()).inner_margin(Margin::symmetric(16, 14)))
                .show(ui, |ui| {
                    ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            show_credits_body(ui, &credits);
                        });
                });
        }
    });

    if should_close {
        dialogs.close_credits();
    } else {
        dialogs.credits_focused = is_focused;
        if copy_requested {
            actions.push(AppAction::CopyToClipboard {
                text: credits.credits_text(),
                label: "Copied guide credits to clipboard".into(),
            });
        }
        if reveal_requested {
            actions.push(AppAction::RevealInFileManager(credits.path));
        }
    }
}

fn show_credits_body(ui: &mut Ui, credits: &GuideCredits) {
    Grid::new("credits_meta_grid")
        .num_columns(2)
        .spacing([12.0, 4.0])
        .show(ui, |ui| {
            ui.strong("Title:");
            ui.add(egui::Label::new(credits.display_title()).wrap());
            ui.end_row();

            ui.strong("Made With:");
            ui.label(format!(
                "{} ({})",
                credits.header.made_with(),
                credits.header.magic_string()
            ));
            ui.end_row();

            ui.strong("Menus:");
            ui.label(credits.header.menu_count().to_string());
            ui.end_row();

            ui.strong("File:");
            ui.add(egui::Label::new(credits.path.display().to_string()).wrap());
            ui.end_row();

            ui.strong("Size:");
            ui.label(credits.formatted_file_size());
            ui.end_row();

            ui.strong("Created:");
            ui.label(credits.formatted_created());
            ui.end_row();
        });

    ui.add_space(8.0);
    ui.separator();
    ui.add_space(4.0);
    ui.strong("Credits:");
    ui.add_space(4.0);

    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ScrollArea::horizontal()
            .id_salt("credits_text_hscroll")
            .show(ui, |ui| {
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                let font =
                    egui::FontId::new(13.0, egui::FontFamily::Name(GUIDE_FONT_FAMILY.into()));
                for line in credits.header.credits() {
                    ui.label(RichText::new(line).font(font.clone()));
                }
            });
    });
}

fn show_credits_footer(ui: &mut Ui, can_reveal: bool) -> CreditsFooterAction {
    let mut action = CreditsFooterAction::None;
    ui.horizontal(|ui| {
        if ui.button("Copy Credits").clicked() {
            action = CreditsFooterAction::Copy;
        }
        if ui
            .add_enabled(
                can_reveal,
                egui::Button::new(reveal_in_file_manager_label()),
            )
            .clicked()
        {
            action = CreditsFooterAction::RevealFile;
        }
        ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button("Close").clicked() {
                action = CreditsFooterAction::Close;
            }
        });
    });
    action
}

fn show_preferences_dialog(
    ctx: &Context,
    dialogs: &mut DialogState,
    config: &mut AppConfig,
    font_catalog: &FontCatalog,
    actions: &mut Vec<AppAction>,
) {
    if !dialogs.preferences_open {
        dialogs.preferences_focused = false;
        return;
    }

    let mut builder = ViewportBuilder::default()
        .with_app_id(crate::icon::APP_ID)
        .with_title("Preferences")
        .with_inner_size(PREFERENCES_DEFAULT_SIZE)
        .with_min_inner_size(PREFERENCES_MIN_SIZE)
        .with_minimize_button(false)
        .with_maximize_button(false)
        .with_resizable(true)
        .with_taskbar(false)
        .with_window_type(egui::X11WindowType::Dialog);

    if let Some(pos) = dialogs.preferences_initial_pos {
        builder = builder.with_position(pos);
    }

    let mut should_close = false;
    let mut is_focused = false;
    let mut appearance_changed = false;
    let mut dirty = false;

    ctx.show_viewport_immediate(preferences_viewport_id(), builder, |ui, class| {
        let prefs_ctx = ui.ctx().clone();

        if prefs_ctx.input(|i| i.viewport().close_requested()) {
            should_close = true;
            return;
        }

        is_focused = prefs_ctx.input(|i| i.viewport().focused == Some(true));

        let popup_open = egui::Popup::is_any_open(&prefs_ctx);
        let text_input_focused = prefs_ctx.egui_wants_keyboard_input();
        let dismiss_key = prefs_ctx.input(|i| {
            let cmd = i.modifiers.command;
            let alt = i.modifiers.alt;
            let shift = i.modifiers.shift;

            let close_shortcut =
                !cfg!(target_os = "macos") && cmd && !alt && !shift && i.key_pressed(Key::W);

            (!popup_open && !text_input_focused && i.key_pressed(Key::Escape)) || close_shortcut
        });

        if dismiss_key {
            should_close = true;
            return;
        }

        if class == ViewportClass::EmbeddedWindow {
            ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    show_preferences_body(
                        ui,
                        config,
                        font_catalog,
                        &mut appearance_changed,
                        &mut dirty,
                    );
                });
            ui.add_space(8.0);
            ui.separator();
            if show_close_only_footer(ui) {
                should_close = true;
            }
        } else {
            Panel::bottom("preferences_dialog_footer")
                .frame(Frame::side_top_panel(ui.style()).inner_margin(Margin::symmetric(16, 10)))
                .show(ui, |ui| {
                    if show_close_only_footer(ui) {
                        should_close = true;
                    }
                });

            CentralPanel::default()
                .frame(Frame::central_panel(ui.style()).inner_margin(Margin::symmetric(16, 14)))
                .show(ui, |ui| {
                    ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            show_preferences_body(
                                ui,
                                config,
                                font_catalog,
                                &mut appearance_changed,
                                &mut dirty,
                            );
                        });
                });
        }
    });

    if should_close {
        dialogs.close_preferences();
    } else {
        dialogs.preferences_focused = is_focused;
    }

    if appearance_changed {
        actions.push(AppAction::ApplyAppearance);
    }
    if dirty {
        actions.push(AppAction::MarkDirty);
    }
    if appearance_changed || dirty {
        // Ensure the main window and any detached guide windows live-preview changes immediately.
        ctx.request_repaint();
    }
}

fn show_preferences_body(
    ui: &mut Ui,
    config: &mut AppConfig,
    font_catalog: &FontCatalog,
    appearance_changed: &mut bool,
    dirty: &mut bool,
) {
    ui.heading("Appearance");
    Grid::new("prefs_appearance_grid")
        .num_columns(2)
        .spacing([16.0, 8.0])
        .show(ui, |ui| {
            ui.label("UI Theme:");
            ui.horizontal(|ui| {
                for mode in [ThemeMode::System, ThemeMode::Dark, ThemeMode::Light] {
                    if ui
                        .selectable_value(&mut config.theme, mode, mode.label())
                        .changed()
                    {
                        *appearance_changed = true;
                        *dirty = true;
                    }
                }
            });
            ui.end_row();

            ui.label("UI Font:");
            let ui_font_label = match font_catalog.system_ui_font_name() {
                Some(name) => format!("Use native platform UI font ({name})"),
                None => "Use native platform UI font".to_string(),
            };
            if ui
                .checkbox(&mut config.use_system_ui_font, ui_font_label)
                .changed()
            {
                *appearance_changed = true;
                *dirty = true;
            }
            ui.end_row();

            ui.label("Entry Colour Scheme:");
            if ui
                .checkbox(
                    &mut config.classic_dos_view,
                    "Classic Norton Guide DOS view (blue background)",
                )
                .changed()
            {
                *dirty = true;
            }
            ui.end_row();

            ui.label("Guide Font:");
            egui::ComboBox::from_id_salt("prefs_font_combo")
                .selected_text(&config.font_family)
                .width(260.0)
                .show_ui(ui, |ui| {
                    for family in font_catalog.families() {
                        if ui
                            .selectable_value(&mut config.font_family, family.clone(), family)
                            .changed()
                        {
                            *appearance_changed = true;
                            *dirty = true;
                        }
                    }
                });
            ui.end_row();

            ui.label("Font Size:");
            if ui
                .add(
                    egui::Slider::new(&mut config.font_size, 10.0..=28.0)
                        .suffix(" pt")
                        .step_by(0.5),
                )
                .changed()
            {
                *dirty = true;
            }
            ui.end_row();

            ui.label("Sidebar Position:");
            ui.horizontal(|ui| {
                if ui
                    .selectable_value(&mut config.sidebar_side, SidebarSide::Left, "Left")
                    .changed()
                {
                    *dirty = true;
                }
                if ui
                    .selectable_value(&mut config.sidebar_side, SidebarSide::Right, "Right")
                    .changed()
                {
                    *dirty = true;
                }
            });
            ui.end_row();
        });

    ui.add_space(10.0);
    ui.separator();
    ui.heading("Search Behaviour");
    if ui
        .checkbox(
            &mut config.short_entry_prefer_bol,
            "Prefer beginning-of-line hits when searching Short entries",
        )
        .changed()
    {
        *dirty = true;
    }

    ui.add_space(10.0);
    ui.separator();
    egui::CollapsingHeader::new(RichText::new("Search Match Highlights").strong())
        .default_open(false)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.weak("Used for in-entry Find matches in both Classic and Modern views.");
                if ui.button("Reset").clicked() {
                    config.search_highlight_colours.reset();
                    *dirty = true;
                }
            });
            Grid::new("prefs_search_hl_grid")
                .num_columns(3)
                .spacing([12.0, 6.0])
                .show(ui, |ui| {
                    ui.strong("Highlight");
                    ui.strong("Foreground");
                    ui.strong("Background");
                    ui.end_row();

                    ui.label("Active Match");
                    if ui
                        .color_edit_button_srgb(&mut config.search_highlight_colours.active_fg)
                        .changed()
                    {
                        *dirty = true;
                    }
                    if ui
                        .color_edit_button_srgb(&mut config.search_highlight_colours.active_bg)
                        .changed()
                    {
                        *dirty = true;
                    }
                    ui.end_row();

                    ui.label("Other Matches");
                    if ui
                        .color_edit_button_srgb(&mut config.search_highlight_colours.match_fg)
                        .changed()
                    {
                        *dirty = true;
                    }
                    if ui
                        .color_edit_button_srgb(&mut config.search_highlight_colours.match_bg)
                        .changed()
                    {
                        *dirty = true;
                    }
                    ui.end_row();
                });
        });

    ui.add_space(6.0);
    egui::CollapsingHeader::new(RichText::new("Classic DOS Text Roles").strong())
        .default_open(true)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.weak("DOS colour slots (0–F) used for implicit styles in Classic DOS View.");
                if ui.button("Reset").clicked() {
                    config.classic_roles.reset();
                    *dirty = true;
                }
            });
            Grid::new("prefs_classic_roles_grid")
                .num_columns(3)
                .spacing([12.0, 6.0])
                .show(ui, |ui| {
                    ui.strong("Role");
                    ui.strong("Foreground");
                    ui.strong("Background");
                    ui.end_row();

                    let role_rows: [(&str, &mut u8, &mut u8); 5] = [
                        (
                            "Normal",
                            &mut config.classic_roles.normal_fg,
                            &mut config.classic_roles.normal_bg,
                        ),
                        (
                            "Bold (^b)",
                            &mut config.classic_roles.bold_fg,
                            &mut config.classic_roles.bold_bg,
                        ),
                        (
                            "Underline (^u)",
                            &mut config.classic_roles.underline_fg,
                            &mut config.classic_roles.underline_bg,
                        ),
                        (
                            "Reverse (^r)",
                            &mut config.classic_roles.reverse_fg,
                            &mut config.classic_roles.reverse_bg,
                        ),
                        (
                            "Selected Line",
                            &mut config.classic_roles.selected_fg,
                            &mut config.classic_roles.selected_bg,
                        ),
                    ];

                    for (label, fg_slot, bg_slot) in role_rows {
                        ui.label(label);
                        if dos_slot_picker(ui, ("role_fg", label), fg_slot) {
                            *dirty = true;
                        }
                        if dos_slot_picker(ui, ("role_bg", label), bg_slot) {
                            *dirty = true;
                        }
                        ui.end_row();
                    }
                });
        });

    ui.add_space(6.0);
    egui::CollapsingHeader::new(RichText::new("DOS 16-Colour Palette").strong())
        .default_open(false)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.weak("Used for explicit ^aXX colour attributes and Classic DOS mode.");
                if ui.button("Reset").clicked() {
                    config.dos_palette.reset();
                    *dirty = true;
                }
            });
            Grid::new("prefs_dos_palette_grid")
                .num_columns(4)
                .spacing([12.0, 6.0])
                .show(ui, |ui| {
                    for row in 0..8 {
                        for col in [row, row + 8] {
                            ui.label(DOS_COLOUR_NAMES[col]);
                            if ui
                                .color_edit_button_srgb(&mut config.dos_palette.colors[col])
                                .changed()
                            {
                                *dirty = true;
                            }
                        }
                        ui.end_row();
                    }
                });
        });

    ui.add_space(6.0);
    egui::CollapsingHeader::new(RichText::new("Modern Entry Colours (Dark)").strong())
        .default_open(false)
        .show(ui, |ui| {
            if show_modern_colour_grid(
                ui,
                "prefs_modern_dark_grid",
                &mut config.modern_dark_colours,
                true,
            ) {
                *dirty = true;
            }
        });

    ui.add_space(6.0);
    egui::CollapsingHeader::new(RichText::new("Modern Entry Colours (Light)").strong())
        .default_open(false)
        .show(ui, |ui| {
            if show_modern_colour_grid(
                ui,
                "prefs_modern_light_grid",
                &mut config.modern_light_colours,
                false,
            ) {
                *dirty = true;
            }
        });
}

fn show_bookmark_dialog(
    ctx: &Context,
    dialog: &mut Option<BookmarkDialogMode>,
    bookmarks: &mut BookmarkStore,
    actions: &mut Vec<AppAction>,
) {
    let Some(mode) = dialog.as_mut() else {
        return;
    };

    let title = match mode {
        BookmarkDialogMode::Add { .. } => "Add Bookmark",
        BookmarkDialogMode::Rename { .. } => "Rename Bookmark",
    };

    let mut open = true;
    let mut commit = false;
    let mut cancelled = false;

    Window::new(title)
        .id(egui::Id::unique("bookmark_modal_dialog"))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .default_width(380.0)
        .show(ctx, |ui| {
            match mode {
                BookmarkDialogMode::Add {
                    name,
                    guide_title,
                    entry_offset,
                    ..
                } => {
                    ui.weak(format!("{guide_title} — offset 0x{entry_offset:X}"));
                    ui.add_space(4.0);
                    ui.label("Bookmark name:");
                    let resp =
                        ui.add(egui::TextEdit::singleline(name).desired_width(f32::INFINITY));
                    paint_text_edit_focus_ring(ui, &resp);
                    if resp.has_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        commit = true;
                    }
                }
                BookmarkDialogMode::Rename { name, .. } => {
                    ui.label("New bookmark name:");
                    let resp =
                        ui.add(egui::TextEdit::singleline(name).desired_width(f32::INFINITY));
                    paint_text_edit_focus_ring(ui, &resp);
                    if resp.has_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        commit = true;
                    }
                }
            }

            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let can_save = match mode {
                    BookmarkDialogMode::Add { name, .. }
                    | BookmarkDialogMode::Rename { name, .. } => !name.trim().is_empty(),
                };
                if ui
                    .add_enabled(can_save, egui::Button::new("Save"))
                    .clicked()
                {
                    commit = true;
                }
                if ui.button("Cancel").clicked() {
                    cancelled = true;
                }
            });
        });

    if commit {
        if let Some(finished) = dialog.take() {
            match finished {
                BookmarkDialogMode::Add {
                    name,
                    guide_path,
                    guide_title,
                    entry_offset,
                    line_index,
                } => {
                    let trimmed = name.trim();
                    if !trimmed.is_empty() {
                        bookmarks.add(
                            trimmed.to_string(),
                            guide_path,
                            guide_title,
                            entry_offset,
                            line_index,
                        );
                        actions.push(AppAction::MarkDirty);
                    }
                }
                BookmarkDialogMode::Rename { id, name } => {
                    let trimmed = name.trim();
                    if !trimmed.is_empty() && bookmarks.rename(id, trimmed.to_string()) {
                        actions.push(AppAction::MarkDirty);
                    }
                }
            }
        }
    } else if !open || cancelled {
        *dialog = None;
    }
}

fn show_about_dialog(ctx: &Context, dialogs: &mut DialogState) {
    if !dialogs.about_open {
        dialogs.about_focused = false;
        return;
    }

    let texture = dialogs
        .app_icon_texture
        .get_or_insert_with(|| crate::icon::load_app_icon_texture(ctx))
        .clone();

    let mut builder = ViewportBuilder::default()
        .with_app_id(crate::icon::APP_ID)
        .with_title("About Guides")
        .with_inner_size(ABOUT_DEFAULT_SIZE)
        .with_min_inner_size(ABOUT_MIN_SIZE)
        .with_minimize_button(false)
        .with_maximize_button(false)
        .with_resizable(true)
        .with_taskbar(false)
        .with_window_type(egui::X11WindowType::Dialog);

    if let Some(pos) = dialogs.about_initial_pos {
        builder = builder.with_position(pos);
    }

    let mut should_close = false;
    let mut is_focused = false;
    let mut outer_rect = None;
    let mut open_legal: Option<LegalNoticeKind> = None;

    ctx.show_viewport_immediate(about_viewport_id(), builder, |ui, class| {
        let about_ctx = ui.ctx().clone();

        if about_ctx.input(|i| i.viewport().close_requested()) {
            should_close = true;
            return;
        }

        is_focused = about_ctx.input(|i| i.viewport().focused == Some(true));
        outer_rect = about_ctx.input(|i| i.viewport().outer_rect);

        let dismiss_key = about_ctx.input(|i| {
            let cmd = i.modifiers.command;
            let ctrl = i.modifiers.ctrl;
            let alt = i.modifiers.alt;
            let shift = i.modifiers.shift;
            let no_mods = !cmd && !ctrl && !alt && !shift;
            let shift_only = shift && !cmd && !ctrl && !alt;

            let close_shortcut =
                !cfg!(target_os = "macos") && cmd && !alt && !shift && i.key_pressed(Key::W);

            i.key_pressed(Key::Escape)
                || (no_mods && i.key_pressed(Key::Q))
                || i.key_pressed(Key::Questionmark)
                || (shift_only && i.key_pressed(Key::Slash))
                || close_shortcut
        });

        if dismiss_key {
            should_close = true;
            return;
        }

        if class == ViewportClass::EmbeddedWindow {
            show_about_header(ui, &texture);
            ui.add_space(8.0);
            ui.separator();
            ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, show_about_shortcuts);
            ui.separator();
            match show_about_footer(ui) {
                AboutFooterAction::None => {}
                AboutFooterAction::OpenLegal(kind) => open_legal = Some(kind),
                AboutFooterAction::Close => should_close = true,
            }
        } else {
            Panel::bottom("about_dialog_footer")
                .frame(Frame::side_top_panel(ui.style()).inner_margin(Margin::symmetric(16, 10)))
                .show(ui, |ui| match show_about_footer(ui) {
                    AboutFooterAction::None => {}
                    AboutFooterAction::OpenLegal(kind) => open_legal = Some(kind),
                    AboutFooterAction::Close => should_close = true,
                });

            CentralPanel::default()
                .frame(Frame::central_panel(ui.style()).inner_margin(Margin::symmetric(16, 14)))
                .show(ui, |ui| {
                    show_about_header(ui, &texture);
                    ui.add_space(8.0);
                    ui.separator();
                    ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, show_about_shortcuts);
                });
        }
    });

    if should_close {
        dialogs.close_about();
    } else {
        dialogs.about_focused = is_focused;
        if outer_rect.is_some() {
            dialogs.about_last_outer_rect = outer_rect;
        }
    }

    if let Some(kind) = open_legal {
        dialogs.open_legal_notice(ctx, kind);
    }
}

fn show_legal_notice_dialog(ctx: &Context, dialogs: &mut DialogState) {
    let Some(kind) = dialogs.legal_notice else {
        dialogs.legal_notice_focused = false;
        return;
    };

    let mut builder = ViewportBuilder::default()
        .with_app_id(crate::icon::APP_ID)
        .with_title(kind.title())
        .with_inner_size(LEGAL_NOTICE_DEFAULT_SIZE)
        .with_min_inner_size(LEGAL_NOTICE_MIN_SIZE)
        .with_minimize_button(false)
        .with_maximize_button(false)
        .with_resizable(true)
        .with_taskbar(false)
        .with_window_type(egui::X11WindowType::Dialog);

    if let Some(pos) = dialogs.legal_notice_initial_pos {
        builder = builder.with_position(pos);
    }

    let mut should_close = false;
    let mut is_focused = false;

    ctx.show_viewport_immediate(legal_notice_viewport_id(), builder, |ui, class| {
        let notice_ctx = ui.ctx().clone();

        if notice_ctx.input(|i| i.viewport().close_requested()) {
            should_close = true;
            return;
        }

        is_focused = notice_ctx.input(|i| i.viewport().focused == Some(true));

        let dismiss_key = notice_ctx.input(|i| {
            let cmd = i.modifiers.command;
            let ctrl = i.modifiers.ctrl;
            let alt = i.modifiers.alt;
            let shift = i.modifiers.shift;
            let no_mods = !cmd && !ctrl && !alt && !shift;

            let close_shortcut =
                !cfg!(target_os = "macos") && cmd && !alt && !shift && i.key_pressed(Key::W);

            i.key_pressed(Key::Escape) || (no_mods && i.key_pressed(Key::Q)) || close_shortcut
        });

        if dismiss_key {
            should_close = true;
            return;
        }

        if class == ViewportClass::EmbeddedWindow {
            show_legal_notice_body(ui, kind);
            ui.add_space(10.0);
            ui.separator();
            if show_close_only_footer(ui) {
                should_close = true;
            }
        } else {
            Panel::bottom("legal_notice_dialog_footer")
                .frame(Frame::side_top_panel(ui.style()).inner_margin(Margin::symmetric(16, 10)))
                .show(ui, |ui| {
                    if show_close_only_footer(ui) {
                        should_close = true;
                    }
                });

            CentralPanel::default()
                .frame(Frame::central_panel(ui.style()).inner_margin(Margin::symmetric(16, 14)))
                .show(ui, |ui| {
                    ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            show_legal_notice_body(ui, kind);
                        });
                });
        }
    });

    if should_close {
        dialogs.close_legal_notice();
    } else {
        dialogs.legal_notice_focused = is_focused;
    }
}

fn show_legal_notice_body(ui: &mut Ui, kind: LegalNoticeKind) {
    ui.add(egui::Label::new(kind.body()).wrap());
    ui.add_space(12.0);
    let url_label = format!("<{GNU_LICENSES_URL}>");
    show_wrapped_spans(
        ui,
        &[
            InlineSpan::Text(
                "You should have received a copy of the GNU General Public License along with \
                 this program.  If not, see ",
            ),
            InlineSpan::Link {
                label: &url_label,
                url: GNU_LICENSES_URL,
            },
            InlineSpan::Text("."),
        ],
    );
}

enum InlineSpan<'a> {
    Text(&'a str),
    Link { label: &'a str, url: &'a str },
}

fn show_wrapped_spans(ui: &mut Ui, spans: &[InlineSpan<'_>]) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(0.0, 2.0);
        ui.spacing_mut().interact_size.y = 0.0;
        for span in spans {
            match *span {
                InlineSpan::Text(text) => {
                    for word in text.split_inclusive(' ') {
                        ui.label(word);
                    }
                }
                InlineSpan::Link { label, url } => {
                    ui.hyperlink_to(label, url);
                }
            }
        }
    });
}

enum AboutFooterAction {
    None,
    OpenLegal(LegalNoticeKind),
    Close,
}

fn show_about_header(ui: &mut Ui, texture: &egui::TextureHandle) {
    ui.horizontal(|ui| {
        ui.add(
            egui::Image::new(egui::load::SizedTexture::from_handle(texture))
                .fit_to_exact_size(egui::vec2(56.0, 56.0)),
        );
        ui.add_space(6.0);
        ui.vertical(|ui| {
            ui.heading("Guides");
            ui.label("Cross-platform GUI Norton Guide reader");
            ui.weak(format!("Version {}", env!("CARGO_PKG_VERSION")));
        });
    });
    ui.add_space(10.0);
    show_wrapped_spans(
        ui,
        &[
            InlineSpan::Text("Guides is created by and maintained by "),
            InlineSpan::Link {
                label: "Dave Pearson",
                url: "https://www.davep.org/",
            },
            InlineSpan::Text("; it is Free Software and can be "),
            InlineSpan::Link {
                label: "found on GitHub",
                url: "https://github.com/davep/guides",
            },
            InlineSpan::Text("."),
        ],
    );
}

fn show_about_footer(ui: &mut Ui) -> AboutFooterAction {
    let mut action = AboutFooterAction::None;
    ui.horizontal(|ui| {
        if ui.button("Licence").clicked() {
            action = AboutFooterAction::OpenLegal(LegalNoticeKind::Licence);
        }
        if ui.button("Warranty").clicked() {
            action = AboutFooterAction::OpenLegal(LegalNoticeKind::Warranty);
        }
        ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button("Close").clicked() {
                action = AboutFooterAction::Close;
            }
        });
    });
    action
}

fn show_close_only_footer(ui: &mut Ui) -> bool {
    let mut close_clicked = false;
    ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
        if ui.button("Close").clicked() {
            close_clicked = true;
        }
    });
    close_clicked
}

fn show_about_shortcuts(ui: &mut Ui) {
    let sections: [(&str, &[(&str, &str)]); 4] = [
        (
            "Guide Menus & See Also",
            &[
                (
                    "m / F10",
                    "Open guide menus (h/l switch menu, j/k/1-9/Enter pick)",
                ),
                ("a", "Open See Also list (j/k/1-9/Enter pick)"),
            ],
        ),
        (
            "Entry Viewer (vi / less style)",
            &[
                ("j / k  or  Up / Down", "Move down / up one line"),
                (
                    "h / l  or  Left / Right",
                    "Scroll horizontally left / right",
                ),
                ("0", "Scroll horizontally to column 0"),
                ("Space / f / PgDn", "Page down"),
                ("b / PgUp", "Page up"),
                ("d / Ctrl+D   u / Ctrl+U", "Half-page down / up"),
                ("g / Home   G / End", "Top / bottom of entry"),
                ("Enter", "Follow link on selected Short-entry line"),
            ],
        ),
        (
            "Search & Navigation",
            &[
                (
                    "/  or  Cmd/Ctrl+F",
                    "Find in current entry (Enter returns focus)",
                ),
                ("n / N  or  F3 / Shift+F3", "Next / previous match in entry"),
                ("Cmd/Ctrl + Shift + F", "Global search (Guide / Directory)"),
                (
                    "Esc / Backspace / q",
                    "Close popup/find bar, or Up to parent",
                ),
                ("H / L  or  Alt+← / Alt+→", "History Back / Forward"),
                (
                    "[ / p / Ctrl+←   ] / Ctrl+→",
                    "Previous / Next entry in guide",
                ),
                ("Cmd/Ctrl + Home", "First entry in guide"),
            ],
        ),
        (
            "Application & Utilities",
            &[
                ("Cmd/Ctrl + O / W", "Open guide / Close tab or window"),
                ("Cmd/Ctrl + Alt + W", "Close other tabs"),
                ("Ctrl+Tab / Ctrl+Shift+Tab", "Next / previous tab in pane"),
                ("Cmd/Ctrl + D", "Bookmark current entry"),
                ("Cmd/Ctrl + B", "Toggle Directory / Bookmarks sidebar"),
                ("y / Y", "Copy selected line / entire entry text"),
                ("i / ?", "Guide credits / Toggle this help dialog"),
                ("Cmd/Ctrl + = / - / 0", "Zoom guide font size"),
            ],
        ),
    ];

    for (title, rows) in sections {
        ui.add_space(6.0);
        ui.strong(title);
        ui.add_space(2.0);
        Grid::new(("about_shortcuts_grid", title))
            .num_columns(2)
            .spacing([18.0, 4.0])
            .show(ui, |ui| {
                for (keys, desc) in rows {
                    ui.code(*keys);
                    ui.add(egui::Label::new(*desc).wrap());
                    ui.end_row();
                }
            });
    }
}

fn show_modern_colour_grid(
    ui: &mut egui::Ui,
    grid_id: &str,
    colours: &mut ModernEntryColours,
    is_dark: bool,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.weak("Used when Classic Norton Guide DOS View is turned off.");
        if ui.button("Reset").clicked() {
            if is_dark {
                colours.reset_dark();
            } else {
                colours.reset_light();
            }
            changed = true;
        }
    });
    Grid::new(grid_id)
        .num_columns(4)
        .spacing([12.0, 6.0])
        .show(ui, |ui| {
            let fields: [(&str, &mut [u8; 3]); 6] = [
                ("Canvas Background", &mut colours.canvas_bg),
                ("Normal Text", &mut colours.normal_fg),
                ("Bold (^b)", &mut colours.bold_fg),
                ("Underline (^u)", &mut colours.underline_fg),
                ("Selected Row", &mut colours.selected_bg),
                ("Hovered Link Row", &mut colours.hovered_bg),
            ];
            let mut iter = fields.into_iter();
            while let Some((label_a, rgb_a)) = iter.next() {
                ui.label(label_a);
                if ui.color_edit_button_srgb(rgb_a).changed() {
                    changed = true;
                }
                if let Some((label_b, rgb_b)) = iter.next() {
                    ui.label(label_b);
                    if ui.color_edit_button_srgb(rgb_b).changed() {
                        changed = true;
                    }
                }
                ui.end_row();
            }
        });
    changed
}

fn dos_slot_picker(ui: &mut egui::Ui, id_salt: impl egui::AsIdSalt, slot: &mut u8) -> bool {
    let mut changed = false;
    let current = (*slot & 0x0F) as usize;
    egui::ComboBox::from_id_salt(id_salt)
        .selected_text(DOS_COLOUR_NAMES[current])
        .width(135.0)
        .show_ui(ui, |ui| {
            for (idx, name) in DOS_COLOUR_NAMES.iter().enumerate() {
                if ui.selectable_value(slot, idx as u8, *name).changed() {
                    changed = true;
                }
            }
        });
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_bookmark_dialog() -> BookmarkDialogMode {
        BookmarkDialogMode::Rename {
            id: 1,
            name: "Example".into(),
        }
    }

    #[test]
    fn about_window_is_non_modal_and_excluded_from_in_window_dialogs() {
        let mut dialogs = DialogState {
            about_open: true,
            about_focused: true,
            ..Default::default()
        };

        assert!(!dialogs.any_open());
        assert!(!dialogs.close_topmost());
        assert!(dialogs.about_open);

        dialogs.bookmark = Some(sample_bookmark_dialog());
        assert!(dialogs.any_open());
        assert!(dialogs.close_topmost());
        assert!(dialogs.bookmark.is_none());
        assert!(dialogs.about_open);

        dialogs.close_about();
        assert!(!dialogs.about_open);
        assert!(!dialogs.about_focused);
        assert!(dialogs.about_initial_pos.is_none());
    }

    #[test]
    fn centered_window_position_centers_over_parent_including_negative_monitors() {
        let parent = Rect::from_min_size(egui::pos2(100.0, 200.0), egui::vec2(1000.0, 800.0));
        let pos = centered_window_position(parent, egui::vec2(520.0, 560.0));
        assert_eq!(pos, egui::pos2(340.0, 320.0));

        // Secondary monitor to the left of primary with negative X coordinates.
        let left_monitor_parent =
            Rect::from_min_size(egui::pos2(-1200.0, 100.0), egui::vec2(800.0, 600.0));
        let left_pos = centered_window_position(left_monitor_parent, egui::vec2(520.0, 560.0));
        assert_eq!(left_pos, egui::pos2(-1060.0, 120.0));
    }

    #[test]
    fn legal_notice_kind_and_auxiliary_window_close_routing() {
        assert_eq!(LegalNoticeKind::Licence.title(), "Licence");
        assert!(LegalNoticeKind::Licence.body().contains("free software"));
        assert_eq!(LegalNoticeKind::Warranty.title(), "Warranty");
        assert!(
            LegalNoticeKind::Warranty
                .body()
                .contains("WITHOUT ANY WARRANTY")
        );

        let mut dialogs = DialogState {
            about_open: true,
            about_focused: false,
            legal_notice: Some(LegalNoticeKind::Licence),
            legal_notice_focused: true,
            ..Default::default()
        };

        assert!(!dialogs.any_open());
        assert!(dialogs.has_focused_auxiliary_window());

        // Closing focused auxiliary window closes the focused Licence dialog, leaving About open.
        assert!(dialogs.close_focused_auxiliary_window());
        assert!(dialogs.legal_notice.is_none());
        assert!(!dialogs.legal_notice_focused);
        assert!(dialogs.about_open);

        // Focusing About and closing again closes About cleanly.
        dialogs.about_focused = true;
        assert!(dialogs.has_focused_auxiliary_window());
        assert!(dialogs.close_focused_auxiliary_window());
        assert!(!dialogs.about_open);
        assert!(!dialogs.has_focused_auxiliary_window());
    }

    fn sample_guide_credits(title: &str) -> GuideCredits {
        let mut raw = Vec::with_capacity(378);
        raw.extend_from_slice(&0x474Eu16.to_le_bytes()); // "NG" magic
        raw.extend_from_slice(&[0u8; 4]);
        raw.extend_from_slice(&1u16.to_le_bytes()); // 1 menu
        let mut title_buf = [0u8; 40];
        let bytes = title.as_bytes();
        let n = bytes.len().min(40);
        title_buf[..n].copy_from_slice(&bytes[..n]);
        raw.extend_from_slice(&title_buf);
        raw.extend_from_slice(&[0u8; 66 * 5]);

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sample.ng");
        std::fs::write(&path, &raw).unwrap();
        let header = norton_guide::Header::open(&path).unwrap();
        GuideCredits::new(PathBuf::from("/tmp/sample.ng"), header)
    }

    #[test]
    fn credits_window_is_non_modal_and_routes_auxiliary_close() {
        let credits = sample_guide_credits("Clipper 5.2");
        assert_eq!(
            credits_window_title(&credits),
            "Guide Credits — Clipper 5.2"
        );

        let mut dialogs = DialogState {
            credits: Some(credits),
            credits_focused: true,
            credits_initial_pos: Some(egui::pos2(120.0, 140.0)),
            about_open: true,
            about_focused: false,
            ..Default::default()
        };

        // Non-modal: excluded from in-window modal checks and Esc `close_topmost`.
        assert!(!dialogs.any_open());
        assert!(!dialogs.close_topmost());
        assert!(dialogs.credits.is_some());

        // An in-window dialog still closes via `close_topmost` without affecting Credits.
        dialogs.bookmark = Some(sample_bookmark_dialog());
        assert!(dialogs.any_open());
        assert!(dialogs.close_topmost());
        assert!(dialogs.bookmark.is_none());
        assert!(dialogs.credits.is_some());

        // Focused Credits window is tracked as an auxiliary window and closes cleanly on Cmd+W.
        assert!(dialogs.has_focused_auxiliary_window());
        assert!(dialogs.close_focused_auxiliary_window());
        assert!(dialogs.credits.is_none());
        assert!(!dialogs.credits_focused);
        assert!(dialogs.credits_initial_pos.is_none());
        assert!(dialogs.about_open);
        assert!(!dialogs.has_focused_auxiliary_window());
    }

    #[test]
    fn preferences_window_is_non_modal_and_routes_auxiliary_close() {
        let mut dialogs = DialogState {
            preferences_open: true,
            preferences_focused: true,
            preferences_initial_pos: Some(egui::pos2(160.0, 180.0)),
            about_open: true,
            about_focused: false,
            ..Default::default()
        };

        // Non-modal: excluded from in-window modal checks and Esc `close_topmost`.
        assert!(!dialogs.any_open());
        assert!(!dialogs.close_topmost());
        assert!(dialogs.preferences_open);

        // An in-window modal dialog still closes via `close_topmost` without affecting Preferences.
        dialogs.bookmark = Some(sample_bookmark_dialog());
        assert!(dialogs.any_open());
        assert!(dialogs.close_topmost());
        assert!(dialogs.bookmark.is_none());
        assert!(dialogs.preferences_open);

        // Focused Preferences window is tracked as an auxiliary window and closes cleanly on Cmd+W.
        assert!(dialogs.has_focused_auxiliary_window());
        assert!(dialogs.close_focused_auxiliary_window());
        assert!(!dialogs.preferences_open);
        assert!(!dialogs.preferences_focused);
        assert!(dialogs.preferences_initial_pos.is_none());
        assert!(dialogs.about_open);
        assert!(!dialogs.has_focused_auxiliary_window());
    }
}
