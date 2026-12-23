use super::agent_chat_model_load::AgentChatModelLoad;
use crate::app::MyApp;
use eframe::egui::Button;
use eframe::egui::Ui;
use teamy_tracing::gui::DiagnosticReportView;

pub(super) fn show_model_status(ui: &mut Ui, app: &mut MyApp) {
    let catalogue = &app.agent_chat.models;
    let pending = catalogue.pending_action();
    let offline = catalogue.is_offline();
    let action = ui
        .horizontal_wrapped(|ui| {
            let refresh = ui
                .add_enabled(pending.is_none(), Button::new("Refresh models"))
                .clicked();
            let start = offline
                && ui
                    .add_enabled(pending.is_none(), Button::new("Start Ollama"))
                    .clicked();
            if let Some(action) = pending {
                ui.spinner();
                ui.label(action.progress());
            }
            if start {
                Some(AgentChatModelLoad::StartServer)
            } else if refresh {
                Some(AgentChatModelLoad::Refresh)
            } else {
                None
            }
        })
        .inner;
    if let Some(action) = action {
        app.load_agent_chat_models(ui.ctx(), action);
        return;
    }
    if pending.is_some() {
        return;
    }

    if offline {
        if catalogue.models.is_empty() {
            ui.label("Ollama is offline");
        } else {
            ui.weak("Ollama is offline · showing active CTMP model providers");
        }
    }
    if let Some((action, error)) = &catalogue.error {
        ui.colored_label(ui.visuals().error_fg_color, action.failure());
        ui.collapsing("Error details", |ui| {
            DiagnosticReportView::new(error).show(ui)
        });
    } else if !offline && catalogue.models.is_empty() && catalogue.ctmp_errors.is_empty() {
        ui.label("No models installed on Ollama or active CTMP model providers.");
    }
    for (mod_id, error) in &catalogue.ctmp_errors {
        ui.colored_label(
            ui.visuals().error_fg_color,
            format!("Could not load models from CTMP provider `{mod_id}`"),
        );
        ui.push_id(("ctmp-model-error", mod_id), |ui| {
            ui.collapsing("Error details", |ui| {
                DiagnosticReportView::new(error).show(ui)
            });
        });
    }
}
