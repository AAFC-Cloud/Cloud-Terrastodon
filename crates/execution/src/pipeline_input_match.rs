use crate::PipelineInputAuthorization;
use crate::ResourceKind;
use facet::Facet;

/// Predicate on a present pipeline input. An absent predicate leaves input unconstrained.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum PipelineInputMatch {
    AnyInput,
    ExactShape(String),
    ExactValueDigest { shape: String, value_digest: String },
    ResourceIdentity { kind: ResourceKind, id: String },
}

impl PipelineInputMatch {
    pub fn matches(&self, input: Option<&PipelineInputAuthorization>) -> bool {
        let Some(input) = input else { return false };
        match self {
            Self::AnyInput => true,
            Self::ExactShape(shape) => shape == &input.shape,
            Self::ExactValueDigest {
                shape,
                value_digest,
            } => shape == &input.shape && input.digest().as_ref() == Some(value_digest),
            Self::ResourceIdentity { kind, id } => input
                .resource
                .as_ref()
                .is_some_and(|r| !r.revoked && r.kind == *kind && r.id == *id),
        }
    }
}

cloud_terrastodon_registry::register_thing!(PipelineInputMatch);
