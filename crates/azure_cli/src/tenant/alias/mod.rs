use cloud_terrastodon_app::CliOutput;
use facet::Facet;
pub mod azure_tenant_alias_add_cli;
pub mod azure_tenant_alias_list_cli;
mod azure_tenant_alias_list_output;
pub mod azure_tenant_alias_remove_cli;

pub use azure_tenant_alias_add_cli::AzureTenantAliasAddArgs;
pub use azure_tenant_alias_list_cli::AzureTenantAliasListArgs;
pub use azure_tenant_alias_list_output::AzureTenantAliasListOutput;
pub use azure_tenant_alias_remove_cli::AzureTenantAliasRemoveArgs;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;

/// Alias-related commands for tracked Azure tenants.
#[derive(Facet, Debug, Clone)]
pub struct AzureTenantAliasArgs {
    #[facet(figue::subcommand)]
    pub command: AzureTenantAliasCommand,
}

#[derive(Facet, Debug, Clone)]
#[repr(u8)]
pub enum AzureTenantAliasCommand {
    /// Add one or more aliases to a tracked tenant.
    Add(AzureTenantAliasAddArgs),
    /// List tracked tenant aliases.
    List(AzureTenantAliasListArgs),
    /// Remove one or more aliases from a tracked tenant.
    Remove(AzureTenantAliasRemoveArgs),
}

impl AzureTenantAliasArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        let cancellation = executor.cancellation();
        match self.command {
            AzureTenantAliasCommand::Add(args) => Box::pin(args.invoke(cancellation)).await,
            AzureTenantAliasCommand::List(args) => Box::pin(args.invoke(executor)).await,
            AzureTenantAliasCommand::Remove(args) => Box::pin(args.invoke(cancellation)).await,
        }
    }
}
