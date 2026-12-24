use crate::DisclosureRuleScope;
use crate::SafetyRuleTemplate;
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

/// Generate a shell rule to inspect, edit and propose with safety rule add.
#[derive(Debug, Facet)]
pub struct SafetyRuleTemplateArgs {
    /// human-reads, share-prepare-errors, share-read-only-results, permit-account or deny-account.
    #[facet(figue::positional)]
    pub template: SafetyRuleTemplate,
    /// Account ID or alias for an account template.
    #[facet(figue::named)]
    pub account: Option<CloudTerrastodonAccountArgument>,
    /// Tenant ID or alias for an account template.
    #[facet(figue::named)]
    pub tenant: Option<AzureTenantArgument<'static>>,
}

impl SafetyRuleTemplateArgs {
    pub fn expression(&self) -> Result<ShellRuleExpression> {
        if !self.template.requires_account_and_tenant() {
            ensure!(
                self.account.is_none() && self.tenant.is_none(),
                "this template takes no account or tenant"
            );
            return match self.template {
                SafetyRuleTemplate::HumanReads => r#"if { $request | is Execution } { if { $request.origin | is ExecutionOrigin::User } { if { $request.read_only() | is true } { permit } } }"#.parse(),
                SafetyRuleTemplate::SharePrepareErrors => {
                    DisclosureRuleScope::share_prepare_errors_expression()
                }
                SafetyRuleTemplate::ShareReadOnlyResults => {
                    DisclosureRuleScope::share_read_only_results_expression()
                }
                SafetyRuleTemplate::PermitAccount | SafetyRuleTemplate::DenyAccount => unreachable!(),
            };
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
        match self.template {
            SafetyRuleTemplate::DenyAccount => format!(
                r#"if {{ $request.origin | is ExecutionOrigin::Agent }} {{
            if {{ $request.account_selectors() | where {{ $_ == {account} }} | count | is >= 1 }} {{
                if {{ $request.tenant_selectors() | where {{ $_ == {tenant} }} | count | is >= 1 }} {{
                    deny --reason "This profile blocks the selected account and tenant"
                }}
            }}
        }}"#
            )
            .parse(),
            SafetyRuleTemplate::PermitAccount => format!(
                r#"if {{ $request | is Execution }} {{
            if {{ $request.origin | is ExecutionOrigin::Agent }} {{
                if {{ $request.account_selectors() | where {{ $_ == {account} }} | count | is >= 1 }} {{
                    if {{ $request.tenant_selectors() | where {{ $_ == {tenant} }} | count | is >= 1 }} {{
                        if {{ $request.read_only() | is true }} {{ permit }}
                    }}
                }}
            }}
        }}"#
            )
            .parse(),
            SafetyRuleTemplate::HumanReads
            | SafetyRuleTemplate::SharePrepareErrors
            | SafetyRuleTemplate::ShareReadOnlyResults => {
                unreachable!()
            }
        }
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

cloud_terrastodon_registry::register_thing!(SafetyRuleTemplateArgs);
cloud_terrastodon_registry::register_agent_command!(SafetyRuleTemplateArgs, effects = []);
crate::register_shell_command_context!(
    SafetyRuleTemplateArgs,
    ShellCommandContextRequirement::new::<SafetyRuleTemplateArgs>()
        .with_required_contexts(&[
            ShellContextKind::ShellWorkspace,
            ShellContextKind::RuleRefinement
        ])
        .with_rule_management(true),
);
