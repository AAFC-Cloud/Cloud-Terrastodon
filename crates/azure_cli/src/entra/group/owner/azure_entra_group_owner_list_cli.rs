use crate::AzureShellCommand;
use crate::AzureShellIdentity;
use crate::azure_shell_command::prepare_azure_shell_identity;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureAuthenticationArgs;
use cloud_terrastodon_azure::EntraGroupId;
use cloud_terrastodon_azure::EntraGroupOwnerListRequest;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_execution::ExecutionFuture;
use eyre::Result;
use facet::Facet;
use facet::Shape;

/// List the direct owners of an Entra group.
#[derive(Facet, Debug, Clone)]
pub struct AzureEntraGroupOwnerListArgs {
    #[facet(flatten)]
    pub authentication: AzureAuthenticationArgs,

    /// Entra group object ID.
    #[facet(figue::named, proxy = String)]
    pub group_id: EntraGroupId,

    /// Fetch fresh data from Microsoft Graph.
    #[facet(figue::named, default)]
    pub no_cache: bool,
}

impl AzureEntraGroupOwnerListArgs {
    pub async fn invoke(&self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        let authentication = self.authentication.resolve(executor).await?;
        let owners = EntraGroupOwnerListRequest {
            authentication,
            group_id: self.group_id,
        }
        .execute(executor)
        .with_invalidation(self.no_cache)
        .await?;

        Ok(CliOutput::facet(owners))
    }
}

impl AzureShellCommand for AzureEntraGroupOwnerListArgs {
    fn argument_shape(&self) -> &'static Shape {
        Self::SHAPE
    }

    fn output_shape(&self) -> &'static Shape {
        <EntraGroupOwnerListRequest as ExecutableRequest>::Output::SHAPE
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
        Box::pin(AzureEntraGroupOwnerListArgs::invoke(self, executor))
    }
}

cloud_terrastodon_registry::register_agent_command!(
    AzureEntraGroupOwnerListArgs,
    ask_by_default: true,
    requests = [EntraGroupOwnerListRequest],
);
