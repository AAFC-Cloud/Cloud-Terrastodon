use super::account_login_azure_devops_cli::AccountLoginAzureDevOpsArgs;
use super::account_login_gitea_cli::AccountLoginGiteaArgs;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AccountLoginAzureArgs;
use cloud_terrastodon_bmc_helix_cli::AccountLoginHelixArgs;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use facet::Facet;

/// Sign in to a registered account using its service's credential workflow.
#[derive(Debug, Facet)]
pub struct AccountLoginArgs {
    #[facet(figue::subcommand)]
    pub command: AccountLoginCommand,
}

#[derive(Debug, Facet)]
#[repr(u8)]
pub enum AccountLoginCommand {
    Azure(AccountLoginAzureArgs),
    #[facet(rename = "azure-devops")]
    AzureDevOps(AccountLoginAzureDevOpsArgs),
    Gitea(AccountLoginGiteaArgs),
    Helix(AccountLoginHelixArgs),
}

impl AccountLoginArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        match self.command {
            AccountLoginCommand::Azure(args) => Box::pin(args.invoke(executor)).await,
            AccountLoginCommand::AzureDevOps(args) => {
                Box::pin(args.invoke(executor.cancellation())).await
            }
            AccountLoginCommand::Gitea(args) => {
                Box::pin(args.invoke(executor.cancellation())).await
            }
            AccountLoginCommand::Helix(args) => Box::pin(args.invoke(executor)).await,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_login_parses_only_its_service_arguments() -> Result<()> {
        let examples: &[(&[&str], bool)] = &[
            (
                &[
                    "azure",
                    "personal",
                    "--source",
                    "azure-cli",
                    "--device-code",
                ],
                true,
            ),
            (&["azure", "personal", "--source", "pat"], false),
            (&["azure", "personal", "--server", "dev"], false),
            (
                &["helix", "support", "--server", "dev", "--reauthenticate"],
                true,
            ),
            (&["helix", "support", "--device-code"], false),
            (&["azure-devops", "builds"], true),
            (&["azure-devops", "builds", "--source", "browser"], false),
            (&["gitea", "forge"], true),
            (&["gitea", "forge", "--reauthenticate"], false),
            (&["personal", "--source", "azure-cli"], false),
        ];
        for &(arguments, expected_success) in examples {
            let config = figue::builder::<AccountLoginArgs>()?
                .cli(|cli| cli.args(arguments.iter().copied()).strict())
                .build();
            let outcome = figue::Driver::new(config).run().into_result();
            assert_eq!(
                outcome.is_ok(),
                expected_success,
                "{arguments:?}: {outcome:?}"
            );
        }
        Ok(())
    }
}
