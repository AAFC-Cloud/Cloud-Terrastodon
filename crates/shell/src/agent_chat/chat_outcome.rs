use facet::Facet;
#[derive(Clone, Debug, Facet)]
#[repr(u8)]
pub enum ChatOutcome {
    Proposed,
    Validated,
    Running,
    Succeeded(String),
    Failed(String),
    Rejected(String),
    Superseded,
    Interrupted,
}

impl ChatOutcome {
    pub(super) fn restrict(&mut self, visible: &str) {
        if let Self::Succeeded(text) | Self::Failed(text) | Self::Rejected(text) = self {
            *text = visible.to_owned();
        }
    }
}
