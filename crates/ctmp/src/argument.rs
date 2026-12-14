use facet::Facet;

/// A positional argument or option accepted by a shell command.
#[derive(Debug, Clone, PartialEq, Eq, Facet)]
pub struct Argument {
    pub name: String,
    #[facet(default, skip_serializing_if = Vec::is_empty)]
    pub flags: Vec<String>,
    pub value_type: String,
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub label: Option<String>,
    #[facet(default, skip_serializing_if = Vec::is_empty)]
    pub accepted_values: Vec<String>,
    pub required: bool,
    pub repeatable: bool,
    pub counted: bool,
    pub has_default: bool,
    /// Applied before approval so the reviewed values include the actual limit.
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub shell_default: Option<String>,
    #[facet(default, skip_serializing_if = std::ops::Not::not)]
    pub sensitive: bool,
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub description: Option<String>,
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub details: Option<String>,
}
