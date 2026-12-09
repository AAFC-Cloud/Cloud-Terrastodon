use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureAuthenticationArgs;
use cloud_terrastodon_azure::AzurePolicyAssignmentListRequest;
use cloud_terrastodon_azure::PolicyAssignment;
use cloud_terrastodon_azure::Scope;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_execution::ResolvedAuthenticationScope;
use cloud_terrastodon_execution::action_subspace_ref;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::SingleActionSubspace;
use eyre::Result;
use eyre::WrapErr;
use eyre::bail;
use facet::Facet;
use facet::Shape;
use std::sync::Arc;
use tracing::info;

/// Arguments for showing a single Azure policy assignment.
#[derive(Facet, Debug, Clone)]
pub struct AzurePolicyAssignmentShowArgs {
    #[facet(flatten)]
    pub authentication: AzureAuthenticationArgs,

    /// Policy assignment id, name, or display name.
    #[facet(figue::positional)]
    pub policy_assignment: String,
}

impl Operation for AzurePolicyAssignmentShowArgs {
    type Subspace = SingleActionSubspace;
    type Output = Arc<PolicyAssignment>;
    type Error = eyre::Report;

    const OPERATION_SHAPE: &'static Shape = Self::SHAPE;

    fn inspect_arguments<F, R>(&self, inspect: F) -> R
    where
        F: FnOnce(Peek<'_, '_>) -> R,
    {
        inspect(Peek::new(self))
    }

    fn subspace(&self) -> Self::Subspace {
        SingleActionSubspace::Default
    }

    fn subspace_spec(_subspace: Self::Subspace) -> ActionSubspaceSpec {
        ActionSubspaceSpec::new(
            &[],
            [action_subspace_ref::<AzurePolicyAssignmentListRequest>(SingleActionSubspace::Default)],
        )
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move {
            let authentication = self.authentication.resolve(&executor).await?;
            info!(needle = %self.policy_assignment, tenant_id = %authentication.tenant_id, "Fetching Azure policy assignments");
            let policy_assignments = AzurePolicyAssignmentListRequest { authentication }
                .execute(&executor)
                .await?;
            info!(
                count = policy_assignments.len(),
                "Fetched Azure policy assignments"
            );

            let needle = self.policy_assignment.trim();
            if let Some(policy_assignment) = policy_assignments
                .iter()
                .find(|policy_assignment| policy_assignment.id.expanded_form() == needle)
            {
                return Ok(Arc::clone(policy_assignment));
            }

            let mut name_matches = policy_assignments
                .iter()
                .filter(|policy_assignment| {
                    policy_assignment.name.as_str().eq_ignore_ascii_case(needle)
                })
                .collect::<Vec<_>>();
            if name_matches.is_empty() {
                name_matches = policy_assignments
                    .iter()
                    .filter(|policy_assignment| {
                        policy_assignment
                            .properties
                            .display_name
                            .as_deref()
                            .is_some_and(|display_name| display_name.eq_ignore_ascii_case(needle))
                    })
                    .collect::<Vec<_>>();
            }

            match name_matches.len() {
                0 => {
                    bail!("No policy assignment found matching '{}'.", needle);
                }
                1 => Ok(Arc::clone(name_matches.remove(0))),
                _ => {
                    name_matches
                        .sort_by_key(|policy_assignment| policy_assignment.id.expanded_form());
                    let ids = name_matches
                        .iter()
                        .map(|policy_assignment| policy_assignment.id.expanded_form())
                        .collect::<Vec<_>>()
                        .join("\n  ");
                    bail!(
                        "Multiple policy assignments matched '{}'. Use a full resource id.\n  {}",
                        needle,
                        ids
                    );
                }
            }
        })
    }
}

impl AzurePolicyAssignmentShowArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.execute(executor).await?))
    }
}

async fn prepare_policy_assignment_show(
    args: &mut AzurePolicyAssignmentShowArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(executor)
        .await
        .wrap_err("resolving the standalone shell's Azure identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzurePolicyAssignmentShowArgs);
cloud_terrastodon_registry::register_operation!(
    AzurePolicyAssignmentShowArgs,
    cli {
        ask_by_default: true,
    },
);
cloud_terrastodon_app::register_cli_prepare!(
    AzurePolicyAssignmentShowArgs,
    prepare_policy_assignment_show
);
