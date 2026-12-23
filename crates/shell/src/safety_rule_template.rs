use facet::Facet;

/// Starting points for user-authored rules. No template grants permission
/// until a human enables its saved proposal.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Facet)]
#[repr(u8)]
#[facet(rename_all = "kebab-case")]
pub enum SafetyRuleTemplate {
    #[default]
    HumanReads,
    ShareReadOnlyResults,
    PermitAccount,
    DenyAccount,
}

impl SafetyRuleTemplate {
    pub const ALL: [Self; 4] = [
        Self::HumanReads,
        Self::ShareReadOnlyResults,
        Self::PermitAccount,
        Self::DenyAccount,
    ];

    pub const fn requires_account_and_tenant(self) -> bool {
        matches!(self, Self::PermitAccount | Self::DenyAccount)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::HumanReads => "Permit human reads and pure commands",
            Self::ShareReadOnlyResults => {
                "Share outputs and parse errors of read-only commands with the model"
            }
            Self::PermitAccount => "Permit agent reads for one account and tenant",
            Self::DenyAccount => "Deny agent access to one account and tenant",
        }
    }
}

cloud_terrastodon_registry::register_thing!(SafetyRuleTemplate);
