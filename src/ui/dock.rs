//! `egui_dock::TabViewer` implementation for main-window multi-guide tabs & splits.

use std::collections::HashMap;

use egui::{Id, Ui, WidgetText};
use egui_dock::tab_viewer::OnCloseResponse;
use egui_dock::{NodePath, TabViewer};

use crate::storage::{AppConfig, GuideInstanceId};
use crate::ui::AppAction;
use crate::ui::guide_view::{GuideTabState, show_guide_view};

/// Adapts `HashMap<GuideInstanceId, GuideTabState>` to `egui_dock::TabViewer`.
pub struct GuideTabViewer<'a> {
    pub instances: &'a mut HashMap<GuideInstanceId, GuideTabState>,
    pub config: &'a AppConfig,
    pub actions: &'a mut Vec<AppAction>,
    pub docked_tab_count: usize,
}

impl TabViewer for GuideTabViewer<'_> {
    type Tab = GuideInstanceId;

    fn id(&mut self, tab: &mut Self::Tab) -> Id {
        Id::unique(*tab)
    }

    fn title(&mut self, tab: &mut Self::Tab) -> WidgetText {
        if let Some(state) = self.instances.get(tab) {
            state.display_title().into()
        } else {
            "Guide".into()
        }
    }

    fn ui(&mut self, ui: &mut Ui, tab: &mut Self::Tab) {
        if let Some(state) = self.instances.get_mut(tab) {
            show_guide_view(ui, state, self.config, false, self.actions);
        } else {
            ui.centered_and_justified(|ui| {
                ui.label("Guide instance not found.");
            });
        }
    }

    fn context_menu(&mut self, ui: &mut Ui, tab: &mut Self::Tab, _path: NodePath) {
        let id = *tab;
        if ui.button("Detach to OS Window").clicked() {
            self.actions.push(AppAction::DetachToWindow(id));
            ui.close();
        }
        if ui.button("Duplicate Tab").clicked() {
            self.actions.push(AppAction::DuplicateInstance(id));
            ui.close();
        }
        if let Some(credits) = self.instances.get(&id).and_then(|s| s.credits())
            && ui.button("Guide Credits...").clicked()
        {
            self.actions.push(AppAction::ShowCredits(credits));
            ui.close();
        }
        ui.separator();
        if ui
            .add_enabled(
                self.docked_tab_count > 1,
                egui::Button::new("Close Other Tabs"),
            )
            .clicked()
        {
            self.actions.push(AppAction::CloseOtherTabs(id));
            ui.close();
        }
    }

    fn allowed_in_windows(&self, _tab: &mut Self::Tab) -> bool {
        false
    }

    fn on_close(&mut self, tab: &mut Self::Tab) -> OnCloseResponse {
        self.actions.push(AppAction::CloseInstance(*tab));
        OnCloseResponse::Close
    }

    fn scroll_bars(&self, _tab: &Self::Tab) -> [bool; 2] {
        // `GuideView` manages its own two-axis scroll area so menus/toolbar/status stay fixed.
        [false, false]
    }
}
