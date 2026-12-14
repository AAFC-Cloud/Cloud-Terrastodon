use super::agent_chat_thread::AgentChatThread;
use crate::format_token_count::format_token_count;
use cloud_terrastodon_shell::AgentApprovalPolicy;
use eframe::egui::DragValue;
use eframe::egui::Ui;

/// Per-thread runner context and tool-result sharing limits, with explicit
/// inheritance from the selected model's saved defaults.
pub(super) fn show_thread_limits(
    ui: &mut Ui,
    thread: &mut AgentChatThread,
    policy: Option<&AgentApprovalPolicy>,
    model_maximum_context: Option<u64>,
) {
    use eframe::egui::PopupCloseBehavior;
    use eframe::egui::containers::menu::{MenuButton, MenuConfig};
    MenuButton::from_button(eframe::egui::Button::new("Limits"))
        .config(MenuConfig::new().close_behavior(PopupCloseBehavior::CloseOnClickOutside))
        .ui(ui, |ui| {
            show_limits(ui, thread, policy, model_maximum_context)
        });
}

pub(super) fn show_limits(
    ui: &mut Ui,
    thread: &mut AgentChatThread,
    policy: Option<&AgentApprovalPolicy>,
    model_maximum_context: Option<u64>,
) {
    let inherited_context = thread.inherited_context_tokens(policy);
    let loaded_context = thread.context_usage(policy).loaded_context_tokens;
    let (inherited_result_tokens, inherited_result_source) =
        thread.inherited_max_result_tokens(policy);

    ui.set_min_width(280.0);
    ui.strong("Runner context (num_ctx)");
    let mut inherit_context = thread.context_tokens_override.is_none();
    if ui
        .checkbox(&mut inherit_context, "Inherit model default")
        .changed()
    {
        thread.context_tokens_override = if inherit_context {
            None
        } else {
            Some(
                inherited_context
                    .or(model_maximum_context)
                    .or(loaded_context)
                    .unwrap_or(32_768),
            )
        };
    }
    match thread.context_tokens_override {
        None => match inherited_context {
            Some(tokens) => {
                ui.weak(format!(
                    "Model default: {} tokens",
                    format_token_count(tokens)
                ));
            }
            None => {
                let mut description = String::from(if model_maximum_context.is_some() {
                    "Request model maximum"
                } else {
                    "Ollama default"
                });
                if let Some(loaded) = loaded_context {
                    description.push_str(&format!(" · runner {}", format_token_count(loaded)));
                }
                if let Some(maximum) = model_maximum_context {
                    description.push_str(&format!(" · model max {}", format_token_count(maximum)));
                }
                ui.weak(description);
                ui.weak("Larger context windows use more memory. Changes apply on the next turn.");
            }
        },
        Some(current) => {
            let maximum = model_maximum_context.unwrap_or(u64::MAX).max(1024);
            let mut value = current.clamp(1024, maximum);
            if ui
                .add(
                    DragValue::new(&mut value)
                        .speed(1024.0)
                        .range(1024..=maximum)
                        .suffix(" tok"),
                )
                .changed()
            {
                thread.context_tokens_override = Some(value);
            }
            ui.horizontal_wrapped(|ui| {
                for (label, preset) in [("32k", 32_768_u64), ("64k", 65_536), ("128k", 131_072)] {
                    if model_maximum_context.is_none_or(|maximum| preset <= maximum)
                        && ui.small_button(label).clicked()
                    {
                        thread.context_tokens_override = Some(preset);
                    }
                }
                if let Some(maximum) = model_maximum_context
                    && ui.small_button("Max").clicked()
                {
                    thread.context_tokens_override = Some(maximum);
                }
            });
        }
    }
    ui.separator();
    ui.strong("Tool result share limit");
    let mut inherit_result = thread.max_result_tokens_override.is_none();
    if ui
        .checkbox(&mut inherit_result, "Inherit default")
        .changed()
    {
        thread.max_result_tokens_override = if inherit_result {
            None
        } else {
            Some(inherited_result_tokens)
        };
    }
    match thread.max_result_tokens_override {
        None => {
            ui.weak(format!(
                "Using {inherited_result_source}: {} tokens",
                format_token_count(inherited_result_tokens as u64)
            ));
        }
        Some(current) => {
            let mut value = current;
            if ui
                .add(DragValue::new(&mut value).speed(128.0).suffix(" tok"))
                .changed()
            {
                thread.max_result_tokens_override = Some(value);
            }
        }
    }
}
