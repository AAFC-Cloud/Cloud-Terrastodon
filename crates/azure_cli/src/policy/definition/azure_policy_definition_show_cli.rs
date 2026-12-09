use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureAuthenticationArgs;
use cloud_terrastodon_azure::AzurePolicyDefinitionListRequest;
use cloud_terrastodon_azure::PolicyDefinition;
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

/// Arguments for showing a single Azure policy definition.
#[derive(Facet, Debug, Clone)]
pub struct AzurePolicyDefinitionShowArgs {
    #[facet(flatten)]
    pub authentication: AzureAuthenticationArgs,

    /// Policy definition id, name, or display name.
    #[facet(figue::positional)]
    pub policy_definition: String,
}

impl Operation for AzurePolicyDefinitionShowArgs {
    type Subspace = SingleActionSubspace;
    type Output = Arc<PolicyDefinition>;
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
            [action_subspace_ref::<AzurePolicyDefinitionListRequest>(SingleActionSubspace::Default)],
        )
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move {
            let authentication = self.authentication.resolve(&executor).await?;
            info!(needle = %self.policy_definition, tenant_id = %authentication.tenant_id, "Fetching Azure policy definitions");
            let policy_definitions = AzurePolicyDefinitionListRequest { authentication }
                .execute(&executor)
                .await?;
            info!(
                count = policy_definitions.len(),
                "Fetched Azure policy definitions"
            );

            let needle = self.policy_definition.trim();
            if let Some(policy_definition) = policy_definitions
                .iter()
                .find(|policy_definition| policy_definition.id.expanded_form() == needle)
            {
                return Ok(Arc::clone(policy_definition));
            }

            let mut name_matches = policy_definitions
                .iter()
                .filter(|policy_definition| {
                    policy_definition.name.as_str().eq_ignore_ascii_case(needle)
                })
                .collect::<Vec<_>>();
            if name_matches.is_empty() {
                name_matches = policy_definitions
                    .iter()
                    .filter(|policy_definition| {
                        policy_definition
                            .display_name
                            .as_deref()
                            .map(|display_name| display_name.eq_ignore_ascii_case(needle))
                            .unwrap_or(false)
                    })
                    .collect::<Vec<_>>();
            }

            match name_matches.len() {
                0 => {
                    bail!("No policy definition found matching '{}'.", needle);
                }
                1 => Ok(Arc::clone(name_matches.remove(0))),
                _ => {
                    name_matches
                        .sort_by_key(|policy_definition| policy_definition.id.expanded_form());
                    let ids = name_matches
                        .iter()
                        .map(|policy_definition| policy_definition.id.expanded_form())
                        .collect::<Vec<_>>()
                        .join("\n  ");
                    bail!(
                        "Multiple policy definitions matched '{}'. Use a full resource id.\n  {}",
                        needle,
                        ids
                    );
                }
            }
        })
    }
}

impl AzurePolicyDefinitionShowArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.execute(executor).await?))
    }
}

async fn prepare_policy_definition_show(
    args: &mut AzurePolicyDefinitionShowArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(executor)
        .await
        .wrap_err("resolving the standalone shell's Azure identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzurePolicyDefinitionShowArgs);
cloud_terrastodon_registry::register_operation!(
    AzurePolicyDefinitionShowArgs,
    cli {
        ask_by_default: true,
    },
);
cloud_terrastodon_app::register_cli_prepare!(
    AzurePolicyDefinitionShowArgs,
    prepare_policy_definition_show
);
