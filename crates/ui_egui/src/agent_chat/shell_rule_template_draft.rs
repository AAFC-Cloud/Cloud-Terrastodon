use cloud_terrastodon_shell::SafetyRuleTemplate;
use cloud_terrastodon_shell::SafetyRuleTemplateArgs;
use cloud_terrastodon_shell::ShellRuleExpression;
use eyre::Result;

/// Editable template inputs, including partially typed account and tenant selectors.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(super) struct ShellRuleTemplateDraft {
    pub template: SafetyRuleTemplate,
    pub account: String,
    pub tenant: String,
}

impl ShellRuleTemplateDraft {
    pub fn expression(&self) -> Result<ShellRuleExpression> {
        let needs_pair = self.template != SafetyRuleTemplate::HumanReads;
        SafetyRuleTemplateArgs {
            template: self.template,
            account: needs_pair
                .then(|| self.account.trim().parse())
                .transpose()?,
            tenant: needs_pair.then(|| self.tenant.trim().parse()).transpose()?,
        }
        .expression()
    }
}
