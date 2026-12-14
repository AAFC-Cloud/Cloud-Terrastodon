use facet::Facet;

/// One observable change to an open window's tabs.
#[derive(Debug, Clone, Eq, PartialEq, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum WindowEventKind {
    /// A tab was added.
    TabOpened { tab_id: u64, target: String },
    /// A tab was closed.
    TabClosed { tab_id: u64, target: String },
    /// The active tab changed.
    ActiveTabChanged { tab_id: u64, target: String },
    /// A tab navigated to another destination.
    NavigationChanged { tab_id: u64, target: String },
}
