use crate::ResourceDescriptor;
use crate::ValueProvenance;
use facet::Facet;
use facet_value::Value;
use sha2::Digest;
use sha2::Sha256;

/// Canonical pipeline input and lineage used in addition to command arguments.
#[derive(Debug, Clone, PartialEq, Eq, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct PipelineInputAuthorization {
    pub shape: String,
    #[facet(default)]
    pub canonical_value: Option<Value>,
    #[facet(default)]
    pub value_digest: Option<String>,
    #[facet(default)]
    pub bound_field: Option<String>,
    #[facet(default)]
    pub resource: Option<ResourceDescriptor>,
    #[facet(default)]
    pub provenance: ValueProvenance,
}

impl PipelineInputAuthorization {
    /// Empty means the value cannot be represented as JSON and cannot authorize a digest match.
    pub fn compute_value_digest(value: &Value) -> String {
        match facet_json::to_string(value) {
            Ok(json) => format!("sha256:{:x}", Sha256::digest(json.as_bytes())),
            Err(error) => {
                tracing::warn!(%error, "Cannot compute pipeline input digest");
                String::new()
            }
        }
    }
    pub(crate) fn digest(&self) -> Option<String> {
        self.canonical_value
            .as_ref()
            .map(Self::compute_value_digest)
            .or_else(|| self.value_digest.clone())
            .filter(|d| {
                d.strip_prefix("sha256:").is_some_and(|hex| {
                    hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit())
                })
            })
    }

    pub fn redacted_for_audit(&self) -> Self {
        let mut audit = self.clone();
        if self.provenance.has_hidden_content() {
            audit.value_digest = self.digest();
            audit.canonical_value = None;
        }
        audit
    }
}

cloud_terrastodon_registry::register_thing!(PipelineInputAuthorization);
