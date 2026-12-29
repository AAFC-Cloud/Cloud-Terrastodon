use facet::Facet;

#[derive(Debug, Clone, Copy, Eq, PartialEq, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum RuleCheckMode {
    AdmissionInspect,
    AdmissionEvaluate,
    Disclosure,
    ChatScopeRejection,
}

cloud_terrastodon_registry::register_thing!(RuleCheckMode);
