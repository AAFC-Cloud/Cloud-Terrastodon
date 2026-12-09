use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureAuthenticationArgs;
use cloud_terrastodon_azure::AzurePrincipalArgument;
use cloud_terrastodon_azure::EntraPrincipal;
use cloud_terrastodon_azure::EntraPrincipalListRequest;
use cloud_terrastodon_azure::EntraPrincipalRequest;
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

/// Show a single Entra (Azure AD) principal.
#[derive(Facet, Debug, Clone)]
pub struct AzureEntraPrincipalShowArgs {
    #[facet(flatten)]
    pub authentication: AzureAuthenticationArgs,

    /// Principal object id, display name, or user principal name.
    #[facet(figue::positional)]
    pub principal: AzurePrincipalArgument<'static>,
}

impl Operation for AzureEntraPrincipalShowArgs {
    type Subspace = SingleActionSubspace;
    type Output = Arc<EntraPrincipal>;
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
            [
                action_subspace_ref::<EntraPrincipalRequest>(SingleActionSubspace::Default),
                action_subspace_ref::<EntraPrincipalListRequest>(SingleActionSubspace::Default),
            ],
        )
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move {
            let authentication = self.authentication.resolve(&executor).await?;
            info!(needle = %self.principal, tenant_id = %authentication.tenant_id, "Fetching Entra principal");

            if let Some(principal_id) = self.principal.as_id() {
                return EntraPrincipalRequest {
                    lookup: (*principal_id).into(),
                    authentication,
                }
                .execute(&executor)
                .await;
            }

            let principals = EntraPrincipalListRequest { authentication }
                .execute(&executor)
                .await?;
            let mut matches = principals
                .values()
                .filter(|principal| self.principal.matches(*principal))
                .collect::<Vec<_>>();

            match matches.len() {
                0 => {
                    bail!("No principal found matching '{}'.", self.principal);
                }
                1 => Ok(Arc::new(matches.remove(0).clone())),
                _ => {
                    matches.sort_by_key(|principal| principal.id().to_string());
                    let ids = matches
                        .iter()
                        .map(|principal| principal.id().to_string())
                        .collect::<Vec<_>>()
                        .join("\n  ");
                    bail!(
                        "Multiple principals matched '{}'. Use a full object id.\n  {}",
                        self.principal,
                        ids
                    );
                }
            }
        })
    }
}

impl AzureEntraPrincipalShowArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.execute(executor).await?))
    }
}

async fn prepare_entra_principal_show(
    args: &mut AzureEntraPrincipalShowArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(executor)
        .await
        .wrap_err("resolving the standalone shell's Azure identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzureEntraPrincipalShowArgs);
cloud_terrastodon_registry::register_operation!(
    AzureEntraPrincipalShowArgs,
    cli {
        ask_by_default: true,
    },
);
cloud_terrastodon_app::register_cli_prepare!(
    AzureEntraPrincipalShowArgs,
    prepare_entra_principal_show
);
