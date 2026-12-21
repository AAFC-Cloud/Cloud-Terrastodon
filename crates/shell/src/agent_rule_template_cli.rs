use crate::AgentRuleTemplate;
use crate::ShellCommandContextRequirement;
use crate::ShellContextKind;
use crate::ShellRuleExpression;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountArgument;
use cloud_terrastodon_azure::AzureTenantArgument;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;

/// Generate a shell rule to inspect, edit and propose with agent rule add.
#[derive(Debug, Facet)]
pub struct AgentRuleTemplateArgs {
    /// human-reads, permit-account or deny-account.
    #[facet(figue::positional)]
    pub template: AgentRuleTemplate,
    /// Account ID or alias for an account template.
    #[facet(figue::named)]
    pub account: Option<CloudTerrastodonAccountArgument>,
    /// Tenant ID or alias for an account template.
    #[facet(figue::named)]
    pub tenant: Option<AzureTenantArgument<'static>>,
}

impl AgentRuleTemplateArgs {
    pub fn expression(&self) -> Result<ShellRuleExpression> {
        if self.template == AgentRuleTemplate::HumanReads {
            ensure!(
                self.account.is_none() && self.tenant.is_none(),
                "human-reads takes no account or tenant"
            );
            return r#"if { $request.origin | is '"user"' } { if { $request.read_only | is true } { permit } }"#.parse();
        }
        let account = self
            .account
            .as_ref()
            .ok_or_else(|| eyre!("Specify an account"))?;
        let tenant = self
            .tenant
            .as_ref()
            .ok_or_else(|| eyre!("Specify a tenant"))?;
        let account = facet_json::to_string(&account.to_string())?;
        let tenant = facet_json::to_string(&tenant.to_string())?;
        let decision = match self.template {
            AgentRuleTemplate::DenyAccount => {
                r#"deny --reason "This profile blocks the selected account and tenant""#
            }
            _ => "if { $request.read_only | is true } { permit }",
        };
        format!(
            r#"if {{ $request.origin | is '"agent"' }} {{
            if {{ $request.account_selectors | where {{ $_ == {account} }} | count | is >= 1 }} {{
                if {{ $request.tenant_selectors | where {{ $_ == {tenant} }} | count | is >= 1 }} {{
                    {decision}
                }}
            }}
        }}"#
        )
        .parse()
    }

    pub(crate) fn invoke(self) -> Result<CliOutput> {
        Ok(CliOutput::facet_with_text(
            self.expression()?,
            |expression, writer, _| {
                writeln!(writer, "{}", expression.diagnostic_definition())?;
                Ok(())
            },
        ))
    }
}

cloud_terrastodon_registry::register_thing!(AgentRuleTemplateArgs);
cloud_terrastodon_registry::register_agent_command!(AgentRuleTemplateArgs, ask_by_default: true, effects = []);
crate::register_shell_command_context!(
    AgentRuleTemplateArgs,
    ShellCommandContextRequirement::new::<AgentRuleTemplateArgs>()
        .with_required_contexts(&[
            ShellContextKind::ShellWorkspace,
            ShellContextKind::RuleRefinement
        ])
        .with_rule_management(true),
);
