use crate::AGENT_CHAT_SYSTEM_PROMPT_TEMPLATE;
use crate::BUILT_IN_SYSTEM_PROMPT_UPDATED_AT;
use facet::Facet;
use jiff::Timestamp;
/// A default follows binary upgrades. A customization keeps its review date.
#[derive(Debug, Clone, PartialEq, Eq, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum SystemPromptSelection {
    BuiltInDefault,
    Customized {
        text: String,
        updated_at: Timestamp,
        based_on_built_in_date: String,
    },
}
impl SystemPromptSelection {
    pub fn text(&self) -> &str {
        match self {
            Self::BuiltInDefault => AGENT_CHAT_SYSTEM_PROMPT_TEMPLATE,
            Self::Customized { text, .. } => text,
        }
    }
    pub fn built_in_newer(&self) -> bool {
        matches!(self,Self::Customized{based_on_built_in_date,..} if based_on_built_in_date=="legacy" || BUILT_IN_SYSTEM_PROMPT_UPDATED_AT>based_on_built_in_date.as_str())
    }
}
cloud_terrastodon_registry::register_thing!(SystemPromptSelection);
