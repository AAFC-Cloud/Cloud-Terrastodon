use cloud_terrastodon_shell::AgentRuleTestArgs;
use cloud_terrastodon_shell::AgentShellStage;
use cloud_terrastodon_shell::HelpCommand;
use eframe::egui::Button;
use eframe::egui::Ui;
use eyre::Result;
use eyre::WrapErr;
use teamy_cancellation::CancellationScope;

/// The selected stage to discuss in a new permissions thread.
pub(super) struct AgentChatRuleRefinement {
    pub command: String,
    pub invocation: String,
}

impl AgentChatRuleRefinement {
    pub(super) fn button(ui: &mut Ui, stage: &AgentShellStage) -> Option<Self> {
        ui.add(Button::new("Refine permissions in new chat").frame_when_inactive(false))
            .clicked()
            .then(|| Self {
                command: stage.command.clone(),
                invocation: stage.invocation.clone(),
            })
    }

    pub(super) fn initial_message(&self, scope: &CancellationScope) -> Result<String> {
        let test_command = AgentRuleTestArgs::test_expression_command(&self.invocation);
        let help = HelpCommand {
            command: ["list", "agent", "rule"].map(str::to_owned).into(),
            short: false,
            text: false,
        }
        .text(scope)
        .wrap_err("generating help for the agent rule commands")?;
        let longest_backtick_run = self
            .invocation
            .split(|character| character != '`')
            .chain(help.split(|character| character != '`'))
            .map(str::len)
            .max()
            .unwrap_or_default();
        let fence = "`".repeat((longest_backtick_run + 1).max(3));
        Ok(format!(
            "Help me refine the permissions for `{}` using this invocation.\n\n\
             {fence}\n{}\n{fence}\n\n\
             Run this test command as written to evaluate the policy without executing the selected command.\n\n\
             {fence}\n{test_command}\n{fence}\n\n\
             Use the test result to explain which rules match. If the test fails, correct the command before interpreting the policy. \
             To inspect execution and disclosure separately, pipe the selected command into `test` in this chat. Never run it on its own. \
             Ask which arguments should match and whether to target execution, disclosure, or both. \
             Once I choose a scope, use `agent rule add` to propose a change for this command. Ask me to review the saved proposal in Rules & Profiles.\n\
             Generated output from `agent rule help list`\n\n\
             {fence}\n{help}\n{fence}",
            self.command, self.invocation,
        ))
    }
}
