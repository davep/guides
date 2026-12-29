//! Collapsible Guide Directory & Bookmarks sidebar (dockable Left or Right).

use egui::{Color32, RichText, ScrollArea, Ui};

use crate::storage::{
    AppConfig, BookmarkStore, DirectorySort, GuideDirectory, GuideInstanceId, SidebarSide,
    SidebarTab,
};
use crate::ui::AppAction;

/// Render the collapsible Guide Directory & Bookmarks sidebar if visible.
pub fn show_sidebar(
    ui: &mut Ui,
    config: &mut AppConfig,
    directory: &mut GuideDirectory,
    bookmarks: &mut BookmarkStore,
    focused_instance: Option<GuideInstanceId>,
    actions: &mut Vec<AppAction>,
) {
    if !config.sidebar_visible {
        return;
    }

    let panel = match config.sidebar_side {
        SidebarSide::Left => egui::Panel::left("guides_sidebar"),
        SidebarSide::Right => egui::Panel::right("guides_sidebar"),
    };

    let response = panel
        .resizable(true)
        .default_size(config.sidebar_width.clamp(180.0, 520.0))
        .min_size(180.0)
        .max_size(520.0)
        .show(ui, |ui| {
            // Top tab switcher + dock side toggle
            ui.horizontal(|ui| {
                if ui
                    .selectable_label(
                        config.sidebar_active_tab == SidebarTab::Directory,
                        format!("Directory ({})", directory.guides.len()),
                    )
                    .clicked()
                {
                    config.sidebar_active_tab = SidebarTab::Directory;
                    actions.push(AppAction::MarkDirty);
                }
                if ui
                    .selectable_label(
                        config.sidebar_active_tab == SidebarTab::Bookmarks,
                        format!("Bookmarks ({})", bookmarks.items.len()),
                    )
                    .clicked()
                {
                    config.sidebar_active_tab = SidebarTab::Bookmarks;
                    actions.push(AppAction::MarkDirty);
                }
            });
            ui.separator();

            match config.sidebar_active_tab {
                SidebarTab::Directory => show_directory_tab(ui, directory, actions),
                SidebarTab::Bookmarks => {
                    show_bookmarks_tab(ui, bookmarks, focused_instance, actions)
                }
            }
        });

    let new_width = response.response.rect.width();
    if (new_width - config.sidebar_width).abs() > 2.0 {
        config.sidebar_width = new_width;
        actions.push(AppAction::MarkDirty);
    }
}

fn show_directory_tab(ui: &mut Ui, directory: &mut GuideDirectory, actions: &mut Vec<AppAction>) {
    ui.horizontal_wrapped(|ui| {
        if ui
            .button("+ File")
            .on_hover_text("Add Norton Guide file(s) to the directory")
            .clicked()
        {
            actions.push(AppAction::BrowseAddDirectoryFiles);
        }
        if ui
            .button("+ Folder")
            .on_hover_text("Recursively scan a folder for Norton Guide files")
            .clicked()
        {
            actions.push(AppAction::BrowseAddDirectoryFolder);
        }
        egui::ComboBox::from_id_salt("dir_sort_combo")
            .selected_text(directory.sort.label())
            .width(105.0)
            .show_ui(ui, |ui| {
                for sort in [
                    DirectorySort::TitleAsc,
                    DirectorySort::TitleDesc,
                    DirectorySort::FileNameAsc,
                ] {
                    if ui
                        .selectable_value(&mut directory.sort, sort, sort.label())
                        .changed()
                    {
                        directory.apply_sort();
                        actions.push(AppAction::MarkDirty);
                    }
                }
            });
    });

    ui.add_space(4.0);
    let filter_row_size = egui::vec2(ui.available_width(), ui.spacing().interact_size.y);
    ui.allocate_ui_with_layout(
        filter_row_size,
        egui::Layout::right_to_left(egui::Align::Center),
        |ui| {
            if ui
                .add_enabled(!directory.filter.is_empty(), egui::Button::new("×"))
                .on_hover_text("Clear filter")
                .clicked()
            {
                directory.filter.clear();
                actions.push(AppAction::MarkDirty);
            }
            let field_width = ui.available_width().max(40.0);
            let resp = ui.add_sized(
                [field_width, ui.spacing().interact_size.y],
                egui::TextEdit::singleline(&mut directory.filter).hint_text("Filter guides..."),
            );
            if resp.changed() {
                actions.push(AppAction::MarkDirty);
            }
        },
    );
    ui.separator();

    let entries: Vec<_> = directory
        .filtered()
        .into_iter()
        .map(|g| {
            (
                g.display_title().to_string(),
                g.file_name(),
                g.path.clone(),
                g.path.is_file(),
            )
        })
        .collect();

    let any_missing = entries.iter().any(|(_, _, _, exists)| !exists);
    if any_missing {
        ui.horizontal(|ui| {
            ui.colored_label(Color32::from_rgb(230, 165, 60), "Some guides missing");
            if ui.small_button("Prune").clicked() {
                actions.push(AppAction::PruneDirectory);
            }
        });
        ui.separator();
    }

    if entries.is_empty() {
        ui.add_space(12.0);
        if directory.guides.is_empty() {
            ui.weak("No guides in your directory yet.\nClick '+ File' or '+ Folder' to add .ng guides, or drag-and-drop them here.");
        } else {
            ui.weak("No guides match the current filter.");
        }
        return;
    }

    ScrollArea::vertical()
        .id_salt("guide_dir_list")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.set_min_width(0.0);
            ui.with_layout(egui::Layout::top_down_justified(egui::Align::LEFT), |ui| {
                for (title, filename, path, exists) in entries {
                    let label_text = if exists {
                        RichText::new(&title)
                    } else {
                        RichText::new(format!("{title} (missing)"))
                            .color(Color32::from_rgb(220, 130, 80))
                    };

                    let resp = ui
                        .add(egui::Button::selectable(false, label_text).truncate())
                        .on_hover_text(format!("{filename}\n{}", path.display()));

                    if resp.clicked() {
                        let new_tab = ui.input(|i| i.modifiers.shift || i.modifiers.command);
                        actions.push(AppAction::OpenGuide {
                            path: path.clone(),
                            offset: None,
                            line: None,
                            force_new_tab: new_tab,
                        });
                    }

                    resp.context_menu(|ui| {
                        if ui.button("Open").clicked() {
                            actions.push(AppAction::OpenGuide {
                                path: path.clone(),
                                offset: None,
                                line: None,
                                force_new_tab: false,
                            });
                            ui.close();
                        }
                        if ui.button("Open in New Tab").clicked() {
                            actions.push(AppAction::OpenGuide {
                                path: path.clone(),
                                offset: None,
                                line: None,
                                force_new_tab: true,
                            });
                            ui.close();
                        }
                        if ui.button("Open in New Window").clicked() {
                            actions.push(AppAction::OpenGuideInNewWindow {
                                path: path.clone(),
                                offset: None,
                                line: None,
                            });
                            ui.close();
                        }
                        ui.separator();
                        if ui.button("Guide Credits...").clicked() {
                            actions.push(AppAction::ShowCreditsForPath(path.clone()));
                            ui.close();
                        }
                        ui.separator();
                        if ui.button("Remove from Directory").clicked() {
                            actions.push(AppAction::RemoveFromDirectory(path.clone()));
                            ui.close();
                        }
                    });
                }
            });
        });
}

fn show_bookmarks_tab(
    ui: &mut Ui,
    bookmarks: &mut BookmarkStore,
    focused_instance: Option<GuideInstanceId>,
    actions: &mut Vec<AppAction>,
) {
    ui.horizontal(|ui| {
        if ui
            .add_enabled(
                focused_instance.is_some(),
                egui::Button::new("+ Bookmark Current"),
            )
            .on_hover_text("Bookmark the currently viewed entry (Cmd/Ctrl+D)")
            .clicked()
            && let Some(id) = focused_instance
        {
            actions.push(AppAction::PromptAddBookmark(id));
        }
    });

    ui.add_space(4.0);
    let filter_row_size = egui::vec2(ui.available_width(), ui.spacing().interact_size.y);
    ui.allocate_ui_with_layout(
        filter_row_size,
        egui::Layout::right_to_left(egui::Align::Center),
        |ui| {
            if ui
                .add_enabled(!bookmarks.filter.is_empty(), egui::Button::new("×"))
                .on_hover_text("Clear filter")
                .clicked()
            {
                bookmarks.filter.clear();
                actions.push(AppAction::MarkDirty);
            }
            let field_width = ui.available_width().max(40.0);
            let resp = ui.add_sized(
                [field_width, ui.spacing().interact_size.y],
                egui::TextEdit::singleline(&mut bookmarks.filter).hint_text("Filter bookmarks..."),
            );
            if resp.changed() {
                actions.push(AppAction::MarkDirty);
            }
        },
    );
    ui.separator();

    let items: Vec<_> = bookmarks.filtered().into_iter().cloned().collect();
    if items.is_empty() {
        ui.add_space(12.0);
        if bookmarks.items.is_empty() {
            ui.weak(
                "No bookmarks saved yet.\nPress Cmd/Ctrl+D while reading an entry to bookmark it.",
            );
        } else {
            ui.weak("No bookmarks match the current filter.");
        }
        return;
    }

    ScrollArea::vertical()
        .id_salt("bookmarks_list")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.set_min_width(0.0);
            ui.with_layout(egui::Layout::top_down_justified(egui::Align::LEFT), |ui| {
                for bm in items {
                    let resp = ui
                        .add(egui::Button::selectable(false, RichText::new(&bm.name)).truncate())
                        .on_hover_text(format!(
                            "{}\nOffset: 0x{:X}\n{}",
                            bm.guide_title,
                            bm.entry_offset,
                            bm.guide_path.display()
                        ));

                    if resp.clicked() {
                        let new_tab = ui.input(|i| i.modifiers.shift || i.modifiers.command);
                        actions.push(AppAction::OpenGuide {
                            path: bm.guide_path.clone(),
                            offset: Some(bm.entry_offset),
                            line: bm.line_index,
                            force_new_tab: new_tab,
                        });
                    }

                    resp.context_menu(|ui| {
                        if ui.button("Open").clicked() {
                            actions.push(AppAction::OpenGuide {
                                path: bm.guide_path.clone(),
                                offset: Some(bm.entry_offset),
                                line: bm.line_index,
                                force_new_tab: false,
                            });
                            ui.close();
                        }
                        if ui.button("Open in New Tab").clicked() {
                            actions.push(AppAction::OpenGuide {
                                path: bm.guide_path.clone(),
                                offset: Some(bm.entry_offset),
                                line: bm.line_index,
                                force_new_tab: true,
                            });
                            ui.close();
                        }
                        if ui.button("Open in New Window").clicked() {
                            actions.push(AppAction::OpenGuideInNewWindow {
                                path: bm.guide_path.clone(),
                                offset: Some(bm.entry_offset),
                                line: bm.line_index,
                            });
                            ui.close();
                        }
                        ui.separator();
                        if ui.button("Rename...").clicked() {
                            actions.push(AppAction::PromptRenameBookmark(bm.id));
                            ui.close();
                        }
                        if ui.button("Delete").clicked() {
                            actions.push(AppAction::DeleteBookmark(bm.id));
                            ui.close();
                        }
                    });
                }
            });
        });
}
