use crate::CommandProfileId;
use crate::RuleRevisionRef;
use facet::Facet;

#[derive(Debug, Clone, Eq, PartialEq, Facet)]
pub struct RulePolicySnapshot {
    pub schema: u32,
    pub engine_version: String,
    pub profile: CommandProfileId,
    /// Fingerprint of the linked metadata catalogue, when available. Dynamic
    /// provider state and executable implementation bytes are not included.
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub linked_registry_sha256: Option<String>,
    /// Actual evaluation order, including mandatory baselines if present.
    pub ordered_rules: Vec<RuleRevisionRef>,
}
impl RulePolicySnapshot {
    pub(crate) fn id(&self) -> eyre::Result<String> {
        Ok(cloud_terrastodon_ctmp::digest(
            facet_json::to_string(self)?.as_bytes(),
        ))
    }
}

pub(crate) fn linked_registry_fingerprint() -> Option<String> {
    // Reflect declared metadata only; never call an operation or construct an
    // example value. Cache per process since linked registrations are immutable.
    static DIGEST: std::sync::LazyLock<Option<String>> = std::sync::LazyLock::new(|| {
        let result = (|| -> eyre::Result<String> {
            let catalogue = cloud_terrastodon_registry::RegistryCatalogue::linked()?;
            let mut records = Vec::new();
            for entry in &catalogue.types {
                records.push(format!("type:{}", facet_json::to_string(entry)?));
            }
            for entry in &catalogue.operations {
                records.push(format!("operation:{}", facet_json::to_string(entry)?));
            }
            for entry in &catalogue.functions {
                records.push(format!("function:{}", facet_json::to_string(entry)?));
            }
            records.sort_unstable();
            Ok(cloud_terrastodon_ctmp::digest(
                facet_json::to_string(&records)?.as_bytes(),
            ))
        })();
        result
            .inspect_err(|error| {
                tracing::warn!(
                    error = %format!("{error:#}"),
                    "Computing linked registry fingerprint failed; omitting optional policy snapshot digest"
                );
            })
            .ok()
    });
    DIGEST.clone()
}

cloud_terrastodon_registry::register_thing!(RulePolicySnapshot);
