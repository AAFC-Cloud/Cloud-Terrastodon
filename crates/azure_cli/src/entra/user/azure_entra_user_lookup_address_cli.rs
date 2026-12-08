use cloud_terrastodon_app::CliCommand;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureAuthenticationArgs;
use cloud_terrastodon_azure::EntraDirectoryObjectUser;
use cloud_terrastodon_azure::EntraUserAddressLookupRequest;
use cloud_terrastodon_azure::EntraUserAddressResolution;
use cloud_terrastodon_azure::UserPrincipalName;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::ResolvedAuthenticationScope;
use eyre::WrapErr;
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

impl CliCommand for AzureEntraUserLookupAddressArgs {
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
    ) -> ExecutionFuture<'a, Option<ResolvedAuthenticationScope>> {
        Box::pin(async move {
            self.authentication
                .pin_authentication_scope(executor)
                .await
                .wrap_err("resolving the standalone shell's Azure identity")
                .map(Some)
        })
    }

    fn invoke<'a>(
        &'a self,
        executor: &'a CloudTerrastodonExecutor,
    ) -> ExecutionFuture<'a, CliOutput> {
        Box::pin(AzureEntraUserLookupAddressArgs::invoke(self, executor))
    }
}

cloud_terrastodon_registry::register_thing!(AzureEntraUserLookupAddressArgs);

cloud_terrastodon_app::register_cli_leaf!(
    AzureEntraUserLookupAddressArgs,
    agent_review = {
        ask_by_default: true,
        local_effects: &[],
        requests: &[EntraUserAddressLookupRequest::REGISTERED_EXECUTABLE_REQUEST.descriptor()],
        output_shape: None,
        read_only_usage: None,
    },
);
