use facet::Facet;
#[derive(Debug, Clone, PartialEq, Facet, Copy)]
#[repr(u8)]
pub enum SemanticActionKind {
    Focus,
    Expand,
    Collapse,
    Scroll,
    Select,
    Activate,
}
cloud_terrastodon_registry::register_thing!(SemanticActionKind);
impl std::str::FromStr for SemanticActionKind {
    type Err = eyre::Report;
    fn from_str(s: &str) -> eyre::Result<Self> {
        Ok(match s {
            "focus" => Self::Focus,
            "expand" => Self::Expand,
            "collapse" => Self::Collapse,
            "scroll" => Self::Scroll,
            "select" => Self::Select,
            "activate" => Self::Activate,
            _ => {
                eyre::bail!("unsupported semantic action");
            }
        })
    }
}
