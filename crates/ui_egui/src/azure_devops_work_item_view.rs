/// Present the same work item as a form, reflected object, or serialized text.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum AzureDevOpsWorkItemView {
    #[default]
    Rich,
    Tree,
    Text,
}

impl AzureDevOpsWorkItemView {
    pub const ALL: [Self; 3] = [Self::Rich, Self::Tree, Self::Text];

    pub fn label(self) -> &'static str {
        match self {
            Self::Rich => "Rich",
            Self::Tree => "Facet tree",
            Self::Text => "Text",
        }
    }
}
