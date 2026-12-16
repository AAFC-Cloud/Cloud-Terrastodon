use crate::{
    DenyResponseDraft, OperationAuthorizationArgumentMatch, OperationAuthorizationDecisionRequest,
    OperationAuthorizationScope, OutputDisclosureChoice, PermitResponseDraft, PipelineInputMatch,
    ResourceCapabilityGrant,
};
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
        let context = &request.scope_context;
        let scope = if let Some(id) = &context.tool_call_id {
            OperationAuthorizationScope::ToolCall(id.clone())
        } else {
            OperationAuthorizationScope::cell_run(context, request.origin)?
        };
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
            .resources
            .iter()
            .chain(
                request
                    .pipeline_input
                    .iter()
                    .filter_map(|p| p.resource.as_ref()),
            )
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
