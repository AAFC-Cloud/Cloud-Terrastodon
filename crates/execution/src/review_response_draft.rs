use crate::DenyResponseDraft;
use crate::OperationAuthorizationArgumentMatch;
use crate::OperationAuthorizationDecisionRequest;
use crate::OperationAuthorizationScope;
use crate::OutputDisclosureChoice;
use crate::PermitResponseDraft;
use crate::PipelineInputMatch;
use crate::ResourceCapabilityGrant;
use facet::Facet;

/// Typed review choice awaiting submission.
#[derive(Debug, Clone, PartialEq, Eq, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
#[allow(
    clippy::large_enum_variant,
    reason = "Review drafts are edited individually and expose the inline Facet contract"
)]
pub enum ReviewResponseDraft {
    Permit(PermitResponseDraft),
    Deny(DenyResponseDraft),
}

impl ReviewResponseDraft {
    pub fn allow_once(request: &OperationAuthorizationDecisionRequest) -> eyre::Result<Self> {
        let scope = OperationAuthorizationScope::one_call(request)?;
        let pipeline_match = if let Some(input) = &request.pipeline_input {
            Some(if let Some(value_digest) = input.digest() {
                PipelineInputMatch::ExactValueDigest {
                    shape: input.shape.clone(),
                    value_digest,
                }
            } else if let Some(resource) = &input.resource {
                PipelineInputMatch::ResourceIdentity {
                    kind: resource.kind,
                    id: resource.id.clone(),
                }
            } else {
                eyre::bail!("Missing canonical pipeline input or digest");
            })
        } else {
            None
        };
        let resource_grants = request
            .referenced_resources()
            .map(|r| ResourceCapabilityGrant {
                kind: r.kind,
                id: Some(r.id.clone()),
                allowed_rights: r.required_rights.clone(),
                live_handle_id: r.live_handle_id,
                generation: Some(r.generation),
                delegatable: false,
            })
            .collect();
        Ok(Self::Permit(PermitResponseDraft {
            scope,
            argument_match: OperationAuthorizationArgumentMatch::StructurallyEquivalent(
                request
                    .canonical_arguments
                    .clone()
                    .ok_or_else(|| eyre::eyre!("Missing canonical arguments"))?,
            ),
            pipeline_match,
            resource_grants,
            grant_timespan: None,
            execution_timeout: None,
            max_uses: Some(1),
            output_disclosure: if request.has_hidden_inputs() {
                OutputDisclosureChoice::KeepHiddenFromModel
            } else {
                OutputDisclosureChoice::ShareAutomatically
            },
            note: None,
        }))
    }
}

cloud_terrastodon_registry::register_thing!(ReviewResponseDraft);
