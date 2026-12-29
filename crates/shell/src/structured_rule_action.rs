use facet::Facet;

/// Deliberately distinguish current-request permits, wildcard argument permits,
/// and exact canonical-equivalence permits. Ask is not Abstain.
#[derive(Debug, Clone, PartialEq, Eq, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum StructuredRuleAction {
    Permit,
    PermitAnyArguments,
    PermitEquivalentArguments,
    Deny { reason: String },
    Ask,
    Abstain,
}

cloud_terrastodon_registry::register_thing!(StructuredRuleAction);
