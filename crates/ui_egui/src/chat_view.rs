use facet::Facet;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Facet)]
#[repr(u8)]
pub enum ChatView {
    Conversation,
    Drafts,
    History,
    Permissions,
    Settings,
    Limits,
}

impl ChatView {
    pub fn label(self) -> &'static str {
        match self {
            Self::Conversation => "Conversation",
            Self::Drafts => "Drafts",
            Self::History => "Model context",
            Self::Permissions => "Permissions",
            Self::Settings => "Settings",
            Self::Limits => "Limits",
        }
    }
}
