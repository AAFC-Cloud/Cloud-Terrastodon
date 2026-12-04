use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureAuthenticationArgs;
use cloud_terrastodon_azure::EntraGroupListByMemberRequest;
use cloud_terrastodon_azure::EntraGroupListRequest;
use cloud_terrastodon_azure::EntraPrincipalId;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_execution::ExecutionFuture;
use eyre::Result;
use facet::Facet;
use facet::Shape;
use std::sync::Arc;
use tracing::info;

/// List Entra (Azure AD) groups.
#[derive(Facet, Debug, Clone)]
pub struct AzureEntraGroupListArgs {
    #[facet(flatten)]
    pub authentication: AzureAuthenticationArgs,

    /// Only list groups containing this principal, including nested group membership.
    #[facet(figue::named)]
    pub for_member: Option<EntraPrincipalId>,

    /// Refresh the cached group list.
    #[facet(figue::named, default)]
    pub no_cache: bool,
}

impl AzureEntraGroupListArgs {
    pub async fn invoke(&self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        let authentication = self.authentication.resolve(executor).await?;
        let groups = match self.for_member {
            Some(principal_id) => {
                info!(tenant_id = %authentication.tenant_id, %principal_id, "Fetching Entra groups for principal");
                Arc::new(
                    EntraGroupListByMemberRequest {
                        principal_id: (principal_id),
                        authentication,
                    }
                    .execute(executor)
                    .with_invalidation(self.no_cache)
                    .await?,
                )
            }
            None => {
                info!(tenant_id = %authentication.tenant_id, "Fetching Entra groups");
                EntraGroupListRequest { authentication }
                    .execute(executor)
                    .with_invalidation(self.no_cache)
                    .await?
            }
        };

        Ok(CliOutput::facet(groups))
    }
}
use crate::AzureShellCommand;
use crate::AzureShellIdentity;
use crate::azure_shell_command::prepare_azure_shell_identity;

impl AzureShellCommand for AzureEntraGroupListArgs {
    fn argument_shape(&self) -> &'static Shape {
        Self::SHAPE
    }

    fn output_shape(&self) -> &'static Shape {
        <EntraGroupListRequest as ExecutableRequest>::Output::SHAPE
    }

    fn prepare<'a>(
        &'a mut self,
        executor: &'a CloudTerrastodonExecutor,
    ) -> ExecutionFuture<'a, Option<AzureShellIdentity>> {
        Box::pin(prepare_azure_shell_identity(
            &mut self.authentication,
            executor,
        ))
    }

    fn invoke<'a>(
        &'a self,
        executor: &'a CloudTerrastodonExecutor,
    ) -> ExecutionFuture<'a, CliOutput> {
        Box::pin(AzureEntraGroupListArgs::invoke(self, executor))
    }
}

cloud_terrastodon_registry::register_agent_command!(
    AzureEntraGroupListArgs,
    ask_by_default: true,
    requests = [EntraGroupListRequest, EntraGroupListByMemberRequest],
);
