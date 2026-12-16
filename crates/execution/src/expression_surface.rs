use facet::Facet;

/// UI or terminal surface that submitted an expression.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum ExpressionSurface {
    Omnibar,
    NotebookCell,
    AgentChat,
    Chrome,
    NavEntry,
    TerminalCli,
}

cloud_terrastodon_registry::register_thing!(ExpressionSurface);
