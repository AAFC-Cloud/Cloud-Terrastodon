use super::agent_approval_policy::AgentApprovalPolicy;
use super::agent_approval_rule::AgentApprovalRule;
use super::agent_chat_review::AgentChatReview;
use super::agent_chat_turn_event::AgentChatTurnEvent;
use crate::capture_gui_failure::capture_gui_failure;
use crate::gui_work_cache::GuiWorkCache;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_app::OutputFormat;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::ExecutionOrigin;
use cloud_terrastodon_ollama::OllamaToolHandler;
use cloud_terrastodon_ollama_types::OllamaToolCall;
use cloud_terrastodon_ollama_types::OllamaToolDefinition;
use cloud_terrastodon_ollama_types::OllamaToolFunctionDefinition;
use cloud_terrastodon_ollama_types::OllamaToolKind;
use cloud_terrastodon_shell::AgentShellCommand;
use cloud_terrastodon_shell::CloudTerrastodonShellExpression;
use eframe::egui::Context;
use eyre::Result;
use eyre::WrapErr;
use std::io::Cursor;
use tokio::sync::mpsc::UnboundedSender;
use tokio::sync::oneshot;

/// Advertises only the typed shell and admits operations through two separate reviews.
pub(super) struct AgentChatToolHandler {
    pub rules: AgentApprovalPolicy,
    pub supports_tools: bool,
    pub work_cache: GuiWorkCache,
    pub events: UnboundedSender<AgentChatTurnEvent>,
    pub ctx: Context,
}

impl AgentChatToolHandler {
    pub const NAME: &str = "shell_execute";

    pub(super) fn publish(&self, event: AgentChatTurnEvent) -> Result<()> {
        self.events
            .send(event)
            .map_err(|_| eyre::eyre!("agent chat turn closed"))?;
        self.ctx.request_repaint();
        Ok(())
    }

    async fn review(
        &self,
        rule: AgentApprovalRule,
        title: &'static str,
        summary: String,
    ) -> Result<bool> {
        match rule {
            AgentApprovalRule::Allow => Ok(true),
            AgentApprovalRule::Deny => Ok(false),
            AgentApprovalRule::Ask => {
                let (answer, decision) = oneshot::channel();
                self.publish(AgentChatTurnEvent::Review(AgentChatReview {
                    title,
                    summary,
                    answer,
                }))?;
                decision.await.wrap_err("agent chat approval was dismissed")
            }
        }
    }

    fn reject(&self, message: String) -> Result<String> {
        self.publish(AgentChatTurnEvent::Tool(message.clone()))?;
        Ok(message)
    }
}

impl OllamaToolHandler for AgentChatToolHandler {
    fn definitions(&self) -> Result<Vec<OllamaToolDefinition>> {
        if !self.supports_tools || self.rules.shell_tool == AgentApprovalRule::Deny {
            return Ok(Vec::new());
        }
        let commands = AgentShellCommand::catalogue()
            .map_err(|error| eyre::eyre!("reflecting the agent shell commands: {error:#}"))?
            .iter()
            .map(|command| format!("{}: {}", command.display_name(), command.description))
            .collect::<Vec<_>>()
            .join("\n");
        Ok(vec![OllamaToolDefinition {
            kind: OllamaToolKind::Function,
            function: OllamaToolFunctionDefinition {
                name: Self::NAME.parse()?,
                description: format!(
                    concat!(
                        "Run one Cloud Terrastodon shell expression after user approval. ",
                        "Join commands with | to pass the previous result. ",
                        "Example: az resource-group list --account ACCOUNT --tenant TENANT | limit 3. ",
                        "Azure requires both account and tenant IDs or aliases. ",
                        "Ask the user for any missing identity. Use top N or limit N to bound the result.\n",
                        "Available commands:\n{}"
                    ),
                    commands
                ),
                parameters: facet_json::from_str(
                    r#"{"type":"object","properties":{"command":{"type":"string","description":"Agent shell commands separated by |, for example time | echo."}},"required":["command"],"additionalProperties":false}"#,
                )?,
            },
        }])
    }

    fn invoke<'a>(
        &'a self,
        call: &'a OllamaToolCall,
        executor: &'a CloudTerrastodonExecutor,
    ) -> ExecutionFuture<'a, String> {
        Box::pin(async move {
            if call.function.name.as_str() != Self::NAME {
                return self.reject("Unsupported tool".to_owned());
            }
            let arguments = &call.function.arguments;
            let Some(raw) = arguments.get("command").filter(|value| {
                arguments.len() == 1
                    && value.as_ref().trim_start().starts_with('"')
                    && value.as_ref().len() <= 16 * 1024
            }) else {
                return self.reject("shell_execute requires one command string".to_owned());
            };
            let command: String = match facet_json::from_str(raw.as_ref()) {
                Ok(command) => command,
                Err(_) => return self.reject("Invalid shell_execute command string".to_owned()),
            };
            self.publish(AgentChatTurnEvent::Tool(format!(
                "Requested shell_execute\n{command}"
            )))?;
            if !self
                .review(self.rules.shell_tool, "Approve tool call", command.clone())
                .await?
            {
                return self.reject("Tool call denied".to_owned());
            }
            executor.cancellation().bail_if_cancelled()?;
            let expression = match command.parse::<CloudTerrastodonShellExpression>() {
                Ok(expression) => expression,
                Err(error) => return self.reject(format!("Command rejected: {error:#}")),
            };
            let executor = executor.with_origin(ExecutionOrigin::Agent);
            let prepared = match expression.prepare(&executor).await {
                Ok(prepared) => prepared,
                Err(error) => {
                    executor.cancellation().bail_if_cancelled()?;
                    return self.reject(format!("Command could not be prepared: {error:#}"));
                }
            };
            let command_names = prepared
                .agent_commands()
                .iter()
                .map(|command| command.name.as_str())
                .collect::<Vec<_>>()
                .join(" | ");
            if !self
                .review(
                    self.rules.pipeline(prepared.agent_commands()),
                    "Approve parsed pipeline",
                    prepared.approval_summary().to_owned(),
                )
                .await?
            {
                return self.reject("Parsed pipeline denied".to_owned());
            }
            executor.cancellation().bail_if_cancelled()?;
            let output = {
                let job_executor = prepared
                    .needs_work_cache()
                    .then(|| self.work_cache.job_executor(&executor))
                    .transpose()?;
                prepared
                    .invoke(job_executor.as_ref().unwrap_or(&executor))
                    .await
            };
            match output.and_then(|output| render_shell_tool_output(output, &executor)) {
                Ok(result) => {
                    self.publish(AgentChatTurnEvent::Tool(format!(
                        "Completed {command_names}"
                    )))?;
                    Ok(result)
                }
                Err(error) => {
                    executor.cancellation().bail_if_cancelled()?;
                    let report = capture_gui_failure(error, "Agent shell pipeline failed");
                    self.publish(AgentChatTurnEvent::Tool(format!(
                        "Command failed: {:#}",
                        report.report
                    )))?;
                    Ok("The approved pipeline failed. See the thread for details.".to_owned())
                }
            }
        })
    }
}

fn render_shell_tool_output(
    output: CliOutput,
    executor: &CloudTerrastodonExecutor,
) -> Result<String> {
    const MAX_RESULT_BYTES: usize = 16 * 1024;
    // A cursor over a fixed slice caps output before it reaches the model.
    let mut bytes = vec![0; MAX_RESULT_BYTES];
    let mut writer = Cursor::new(bytes.as_mut_slice());
    output
        .write_to(
            Some(OutputFormat::Json),
            false,
            &mut writer,
            executor.cancellation(),
        )
        .wrap_err("rendering the agent shell result within its 16 KiB output limit")?;
    let written = usize::try_from(writer.position())?;
    bytes.truncate(written);
    String::from_utf8(bytes).wrap_err("decoding agent shell output")
}
