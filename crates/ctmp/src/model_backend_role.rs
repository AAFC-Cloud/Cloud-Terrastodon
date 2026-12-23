use facet::Facet;

/// Role of one turn in a CTMP model backend conversation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum ModelBackendRole {
    System,
    User,
    Assistant,
    Tool,
}
