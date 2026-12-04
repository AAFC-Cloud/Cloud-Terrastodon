use crate::AzureShellCommand;
use crate::AzureShellIdentity;
use crate::azure_shell_command::prepare_azure_shell_identity;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureAuthenticationArgs;
use cloud_terrastodon_azure::EntraGroupId;
use cloud_terrastodon_azure::EntraGroupMembersListRequest;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_execution::ExecutionFuture;
use eyre::Result;
use facet::Facet;
use facet::Shape;
use tracing::info;

/// List the members of an Entra (Azure AD) group.
#[derive(Facet, Debug, Clone)]
pub struct AzureEntraGroupMemberListArgs {
    /// Entra group id (GUID).
    #[facet(figue::named, proxy = String)]
    pub group_id: EntraGroupId,

    #[facet(flatten)]
    pub authentication: AzureAuthenticationArgs,

    /// Refresh the cached member list.
    #[facet(figue::named, default)]
    pub no_cache: bool,
}

impl AzureEntraGroupMemberListArgs {
    const OUTPUT_SHAPE: &'static Shape =
        <EntraGroupMembersListRequest as ExecutableRequest>::Output::SHAPE;

    pub async fn invoke(&self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        let authentication = self.authentication.resolve(executor).await?;
        info!(tenant_id = %authentication.tenant_id, group_id = %self.group_id, "Fetching Entra group members");
        let members = EntraGroupMembersListRequest {
            group_id: self.group_id,
            authentication,
        }
        .execute(executor)
        .with_invalidation(self.no_cache)
        .await?;

        Ok(CliOutput::facet(members))
    }
}

impl AzureShellCommand for AzureEntraGroupMemberListArgs {
    fn argument_shape(&self) -> &'static Shape {
        Self::SHAPE
    }

    fn output_shape(&self) -> &'static Shape {
        Self::OUTPUT_SHAPE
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
        Box::pin(AzureEntraGroupMemberListArgs::invoke(self, executor))
    }
}

cloud_terrastodon_registry::register_agent_command!(
    AzureEntraGroupMemberListArgs,
    ask_by_default: true,
    requests = [EntraGroupMembersListRequest],
    output_shape = AzureEntraGroupMemberListArgs::OUTPUT_SHAPE,
);
