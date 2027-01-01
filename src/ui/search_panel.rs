//! Non-blocking Global Search bottom panel (Guide-Wide and Directory-Wide)
//! with live streaming results, progress bar, cancellation, and full DOS colour previews.

use egui::{Key, Layout, ProgressBar, ScrollArea, Sense, Ui, Vec2};

use crate::render::{
    GuideRenderStyle, build_line_layout_job, paint_text_edit_focus_ring, parse_ng_line,
};
use crate::search::{SearchHit, SearchManager};
use crate::storage::{AppConfig, GlobalSearchSnapshot};
use crate::ui::AppAction;

/// Runtime UI state for the Global Search panel.
#[derive(Debug, Default)]
pub struct GlobalSearchPanelState {
    pub open: bool,
    pub height: f32,
    pub query: String,
    pub hits: Vec<SearchHit>,
    pub status: String,
    pub error: Option<String>,
    pub progress_fraction: f32,
    pub current_guide_label: String,
    pub request_focus: bool,
}

impl GlobalSearchPanelState {
    pub fn from_snapshot(snap: GlobalSearchSnapshot) -> Self {
        Self {
            open: snap.panel_open,
            height: if snap.panel_height > 100.0 {
                snap.panel_height
            } else {
                240.0
            },
            query: snap.query,
            hits: snap.hits,
            status: snap.last_status,
            ..Default::default()
        }
    }

    pub fn to_snapshot(&self) -> GlobalSearchSnapshot {
        GlobalSearchSnapshot {
            panel_open: self.open,
            panel_height: self.height,
            query: self.query.clone(),
            hits: self.hits.clone(),
            last_status: self.status.clone(),
        }
    }
}

/// Render the collapsible bottom Global Search panel.
pub fn show_search_panel(
    ui: &mut Ui,
    panel_state: &mut GlobalSearchPanelState,
    config: &mut AppConfig,
    search_mgr: &SearchManager,
    has_active_guide: bool,
    directory_count: usize,
    actions: &mut Vec<AppAction>,
) {
    if !panel_state.open {
        return;
    }

    let is_running = search_mgr.is_running();

    let response = egui::Panel::bottom("global_search_panel")
        .resizable(true)
        .default_size(panel_state.height.clamp(140.0, 520.0))
        .min_size(140.0)
        .max_size(520.0)
        .show(ui, |ui| {
            // Controls row
            ui.horizontal_wrapped(|ui| {
                ui.strong("Search:");
                let resp = ui.add(
                    egui::TextEdit::singleline(&mut panel_state.query)
                        .desired_width(240.0)
                        .hint_text("Search guides..."),
                );
                paint_text_edit_focus_ring(ui, &resp);
                if panel_state.request_focus {
                    resp.request_focus();
                    panel_state.request_focus = false;
                }
                if resp.changed() {
                    actions.push(AppAction::MarkDirty);
                }
                if resp.has_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                    actions.push(AppAction::StartGlobalSearch);
                }

                let can_search = !panel_state.query.is_empty()
                    && (config.search_include_short || config.search_include_long)
                    && if config.search_all_guides {
                        directory_count > 0
                    } else {
                        has_active_guide
                    };

                if is_running {
                    if ui.button("Stop").clicked() {
                        actions.push(AppAction::StopGlobalSearch);
                    }
                } else if ui
                    .add_enabled(can_search, egui::Button::new("Search"))
                    .clicked()
                {
                    actions.push(AppAction::StartGlobalSearch);
                }

                if ui
                    .add_enabled(!panel_state.hits.is_empty() && !is_running, egui::Button::new("Clear"))
                    .clicked()
                {
                    actions.push(AppAction::ClearGlobalSearch);
                }

                ui.separator();

                if ui
                    .radio_value(&mut config.search_all_guides, false, "Current Guide")
                    .changed()
                {
                    actions.push(AppAction::MarkDirty);
                }
                if ui
                    .radio_value(
                        &mut config.search_all_guides,
                        true,
                        format!("All Directory ({directory_count})"),
                    )
                    .changed()
                {
                    actions.push(AppAction::MarkDirty);
                }

                ui.separator();
                if ui
                    .checkbox(&mut config.search_case_sensitive, "Case")
                    .changed()
                {
                    actions.push(AppAction::MarkDirty);
                }
                if ui
                    .checkbox(&mut config.search_use_regex, "Regex")
                    .changed()
                {
                    actions.push(AppAction::MarkDirty);
                }
                if ui
                    .checkbox(&mut config.search_include_short, "Short")
                    .changed()
                {
                    actions.push(AppAction::MarkDirty);
                }
                if ui
                    .checkbox(&mut config.search_include_long, "Long")
                    .changed()
                {
                    actions.push(AppAction::MarkDirty);
                }

                ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("×").on_hover_text("Hide search panel").clicked() {
                        panel_state.open = false;
                        actions.push(AppAction::MarkDirty);
                    }
                });
            });

            // Status / Progress row
            if is_running {
                ui.horizontal(|ui| {
                    ui.add(
                        ProgressBar::new(panel_state.progress_fraction.clamp(0.0, 1.0))
                            .desired_width(180.0)
                            .animate(true),
                    );
                    ui.label(&panel_state.status);
                    if !panel_state.current_guide_label.is_empty() {
                        ui.weak(format!("— {}", panel_state.current_guide_label));
                    }
                });
            } else if let Some(err) = &panel_state.error {
                ui.colored_label(ui.visuals().error_fg_color, err);
            } else if !panel_state.status.is_empty() {
                ui.weak(&panel_state.status);
            }

            ui.separator();

            // Virtualized hit list with DOS colour previews
            if panel_state.hits.is_empty() {
                if !is_running {
                    ui.weak("Enter a query above to search the current guide or your entire guide directory.");
                }
                return;
            }

            let row_height = (config.font_size + 6.0).max(20.0);
            let render_style = GuideRenderStyle {
                palette: &config.dos_palette,
                classic_roles: &config.classic_roles,
                modern_colours: config.modern_colours(ui.visuals().dark_mode),
                search_highlights: &config.search_highlight_colours,
                classic_dos: config.classic_dos_view,
                font_size: config.font_size.min(14.0),
            };

            let total_rows = panel_state.hits.len();
            ScrollArea::vertical()
                .id_salt("global_search_hits_scroll")
                .auto_shrink([false, false])
                .show_rows(ui, row_height, total_rows, |ui, row_range| {
                    for idx in row_range {
                        let hit = &panel_state.hits[idx];
                        let (_, spans) = parse_ng_line(&hit.line_raw);
                        let job = build_line_layout_job(&spans, &render_style, false, &[], None);

                        let (rect, resp) = ui.allocate_exact_size(
                            Vec2::new(ui.available_width(), row_height),
                            Sense::click(),
                        );

                        if resp.hovered() {
                            ui.painter()
                                .rect_filled(rect, 2.0, ui.visuals().widgets.hovered.bg_fill);
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }

                        // Prefix: filename + [S]/[L] badge
                        let prefix = format!(
                            "{:<14} [{}] ",
                            truncate_chars(&hit.guide_filename, 14),
                            match hit.entry_kind {
                                crate::guide_engine::EntryKind::Short => 'S',
                                crate::guide_engine::EntryKind::Long => 'L',
                            }
                        );
                        let prefix_galley = ui.fonts_mut(|f| {
                            f.layout_no_wrap(
                                prefix,
                                egui::FontId::monospace(render_style.font_size),
                                ui.visuals().weak_text_color(),
                            )
                        });
                        let prefix_w = prefix_galley.size().x;
                        let text_y = rect.min.y + ((row_height - prefix_galley.size().y) * 0.5).max(0.0);

                        ui.painter().galley(
                            egui::pos2(rect.min.x + 4.0, text_y),
                            prefix_galley,
                            ui.visuals().weak_text_color(),
                        );

                        let content_galley = ui.fonts_mut(|f| f.layout_job(job));
                        let clip = rect.with_min_x(rect.min.x + prefix_w + 6.0);
                        ui.painter().with_clip_rect(clip).galley(
                            egui::pos2(rect.min.x + prefix_w + 6.0, text_y),
                            content_galley,
                            render_style.default_fg(),
                        );

                        let hit_clone = hit.clone();
                        let resp = resp.on_hover_text(format!(
                            "{} — {} entry (line {}, offset 0x{:X})\n{}",
                            hit.guide_title,
                            hit.entry_kind.label(),
                            hit.line_index + 1,
                            hit.entry_offset,
                            hit.line_plain.trim()
                        ));

                        if resp.clicked() {
                            let new_tab = ui.input(|i| i.modifiers.shift || i.modifiers.command);
                            actions.push(AppAction::OpenGuide {
                                path: hit_clone.guide_path.clone(),
                                offset: Some(hit_clone.entry_offset),
                                line: Some(hit_clone.line_index),
                                force_new_tab: new_tab,
                            });
                        }

                        resp.context_menu(|ui| {
                            if ui.button("Open Result").clicked() {
                                actions.push(AppAction::OpenGuide {
                                    path: hit_clone.guide_path.clone(),
                                    offset: Some(hit_clone.entry_offset),
                                    line: Some(hit_clone.line_index),
                                    force_new_tab: false,
                                });
                                ui.close();
                            }
                            if ui.button("Open Result in New Tab").clicked() {
                                actions.push(AppAction::OpenGuide {
                                    path: hit_clone.guide_path.clone(),
                                    offset: Some(hit_clone.entry_offset),
                                    line: Some(hit_clone.line_index),
                                    force_new_tab: true,
                                });
                                ui.close();
                            }
                            if ui.button("Open Result in New Window").clicked() {
                                actions.push(AppAction::OpenGuideInNewWindow {
                                    path: hit_clone.guide_path.clone(),
                                    offset: Some(hit_clone.entry_offset),
                                    line: Some(hit_clone.line_index),
                                });
                                ui.close();
                            }
                        });
                    }
                });
        });

    let new_height = response.response.rect.height();
    if (new_height - panel_state.height).abs() > 2.0 {
        panel_state.height = new_height;
        actions.push(AppAction::MarkDirty);
    }
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    let mut out: String = s.chars().take(max_chars).collect();
    if s.chars().count() > max_chars && max_chars > 1 {
        out.pop();
        out.push('…');
    }
    out
}
