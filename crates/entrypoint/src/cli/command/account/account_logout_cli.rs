use super::account_logout_all_cli::AccountLogoutAllArgs;
use super::account_logout_helix_cli::AccountLogoutHelixArgs;
use super::account_logout_profile_cli::AccountLogoutProfileArgs;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use facet::Facet;

/// Retire stored sessions for a profile, a Helix server, or all accounts.
#[derive(Debug, Facet)]
pub struct AccountLogoutArgs {
    #[facet(figue::subcommand)]
    pub command: AccountLogoutCommand,
}

#[derive(Debug, Facet)]
#[repr(u8)]
pub enum AccountLogoutCommand {
    All(AccountLogoutAllArgs),
    Helix(AccountLogoutHelixArgs),
    Profile(AccountLogoutProfileArgs),
}

impl AccountLogoutArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        match self.command {
            AccountLogoutCommand::All(args) => Box::pin(args.invoke(executor)).await,
            AccountLogoutCommand::Helix(args) => Box::pin(args.invoke(executor)).await,
            AccountLogoutCommand::Profile(args) => Box::pin(args.invoke(executor)).await,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logout_arguments_follow_the_selected_scope() -> Result<()> {
        let examples: &[(&[&str], bool)] = &[
            (&["all"], true),
            (&["all", "--source", "browser"], false),
            (&["profile", "personal", "--source", "browser"], true),
            (&["profile", "personal", "--server", "dev"], false),
            (&["helix", "support", "--server", "dev"], true),
            (&["helix", "support", "--source", "browser"], false),
        ];
        for &(arguments, expected_success) in examples {
            let config = figue::builder::<AccountLogoutArgs>()?
                .cli(|cli| cli.args(arguments.iter().copied()).strict())
                .build();
            let outcome = figue::Driver::new(config).run().into_result();
            assert_eq!(outcome.is_ok(), expected_success, "{arguments:?}");
        }
        Ok(())
    }
}
