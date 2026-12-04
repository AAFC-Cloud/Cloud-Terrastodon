use crate::AzureShellCommand;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use facet::Facet;
pub mod application_registration;
pub mod azure_entra_cli;
pub mod group;
pub mod oauth2_permission_grant;
pub mod principal;
pub mod role;
pub mod service_principal;
pub mod user;

pub use application_registration::AzureEntraApplicationRegistrationArgs;
pub use azure_entra_cli::AzureEntraCommand;
use cloud_terrastodon_app::CliOutput;
use eyre::Result;
pub use group::AzureEntraGroupArgs;
pub use oauth2_permission_grant::AzureEntraOAuth2PermissionGrantArgs;
pub use principal::AzureEntraPrincipalArgs;
pub use role::AzureEntraRoleArgs;
pub use service_principal::AzureEntraServicePrincipalArgs;
pub use user::AzureEntraUserArgs;

/// Entra (Azure AD) related commands.
#[derive(Facet, Debug, Clone)]
pub struct AzureEntraArgs {
    #[facet(figue::subcommand)]
    pub command: AzureEntraCommand,
}

impl AzureEntraArgs {
    pub(crate) fn shell_command(&mut self) -> Option<&mut dyn AzureShellCommand> {
        self.command.shell_command()
    }

    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        self.command.invoke(executor).await
    }
}
