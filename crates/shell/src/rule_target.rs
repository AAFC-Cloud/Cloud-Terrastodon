use crate::RulePhase;
use facet::Facet;

/// The decisions that a rule may influence. A command permit alone never
/// authorizes sending its output to a model.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum RuleTarget {
    #[default]
    Execute,
    Disclose,
    Both,
}

impl RuleTarget {
    pub const ALL: [Self; 3] = [Self::Execute, Self::Disclose, Self::Both];

    pub const fn includes(self, phase: RulePhase) -> bool {
        matches!(
            (self, phase),
            (Self::Both, _)
                | (Self::Execute, RulePhase::Admission)
                | (Self::Disclose, RulePhase::Disclosure)
        )
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Execute => "Execution",
            Self::Disclose => "Share with model",
            Self::Both => "Both",
        }
    }
}
cloud_terrastodon_registry::register_thing!(RuleTarget);
