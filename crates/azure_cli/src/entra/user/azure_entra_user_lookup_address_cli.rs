use crate::AzureShellCommand;
use crate::AzureShellIdentity;
use crate::azure_shell_command::prepare_azure_shell_identity;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureAuthenticationArgs;
use cloud_terrastodon_azure::EntraDirectoryObjectUser;
use cloud_terrastodon_azure::EntraUserAddressLookupRequest;
use cloud_terrastodon_azure::EntraUserAddressResolution;
use cloud_terrastodon_azure::UserPrincipalName;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_execution::ExecutionFuture;
use eyre::Result;
use eyre::bail;
use facet::Facet;
use facet::Shape;
use std::sync::Arc;

/// Resolve an email address or sign-in name to a single Entra user.
#[derive(Facet, Debug, Clone)]
pub struct AzureEntraUserLookupAddressArgs {
    #[facet(flatten)]
    pub authentication: AzureAuthenticationArgs,

    /// Exact email address or user principal name.
    #[facet(figue::named)]
    pub address: UserPrincipalName,

    /// Return a report with the input address, status, and all candidate users.
    #[facet(figue::named, default)]
    pub report: bool,

    /// Fetch fresh data from Microsoft Graph.
    #[facet(figue::named, default)]
    pub no_cache: bool,
}

impl AzureEntraUserLookupAddressArgs {
    pub async fn invoke(&self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        let authentication = self.authentication.resolve(executor).await?;
        let users = EntraUserAddressLookupRequest {
            authentication,
            address: self.address.clone(),
        }
        .execute(executor)
        .with_invalidation(self.no_cache)
        .await?;
        if self.report {
            return Ok(CliOutput::facet(EntraUserAddressResolution::from_matches(
                self.address.clone(),
                users,
            )));
        }
        match users.as_slice() {
            [user] => Ok(CliOutput::facet(Arc::clone(user))),
            [] => {
                bail!("No Entra user matches address {}", self.address);
            }
            _ => {
                bail!(
                    "Address {} matches {} Entra users",
                    self.address,
                    users.len()
                );
            }
        }
    }
}

impl AzureShellCommand for AzureEntraUserLookupAddressArgs {
    fn argument_shape(&self) -> &'static Shape {
        Self::SHAPE
    }

    fn output_shape(&self) -> &'static Shape {
        if self.report {
            EntraUserAddressResolution::SHAPE
        } else {
            Arc::<EntraDirectoryObjectUser>::SHAPE
        }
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
        Box::pin(AzureEntraUserLookupAddressArgs::invoke(self, executor))
    }
}

cloud_terrastodon_registry::register_agent_command!(
    AzureEntraUserLookupAddressArgs,
    ask_by_default: true,
    requests = [EntraUserAddressLookupRequest],
);
