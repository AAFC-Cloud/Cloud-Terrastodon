use cloud_terrastodon_shell::AgentApprovalRule;
use cloud_terrastodon_shell::AgentCommandRule;
use std::fmt::Write;

pub(super) fn describe_rule(rule: &AgentCommandRule) -> String {
    let mut description = String::from(match rule.action() {
        AgentApprovalRule::Ask => "Ask",
        AgentApprovalRule::Allow => "Permit",
        AgentApprovalRule::Deny => "Deny",
    });
    if let Some(arguments) = rule.exact_arguments() {
        if arguments.is_empty() {
            description.push_str(" with no arguments");
        } else {
            description.push_str(" with these exact arguments");
            for argument in arguments {
                let _ = write!(description, " {argument:?}");
            }
        }
    } else if rule.arguments().is_empty() {
        description.push_str(" for all arguments");
    } else {
        description.push_str(" when ");
        for (index, (name, value)) in rule.arguments().iter().enumerate() {
            if index != 0 {
                description.push_str(" and ");
            }
            let _ = write!(description, "--{name} = {value:?}");
        }
    }
    description
}
