use super::account_session_list_cli::AccountSessionListArgs;
use super::account_session_show_cli::AccountSessionShowArgs;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use facet::Facet;

/// Inspect locally recorded account sign-in states.
#[derive(Debug, Facet)]
pub struct AccountSessionArgs {
    #[facet(figue::subcommand)]
    pub command: AccountSessionCommand,
}

#[derive(Debug, Facet)]
#[repr(u8)]
pub enum AccountSessionCommand {
    List(AccountSessionListArgs),
    Show(AccountSessionShowArgs),
}

impl AccountSessionArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        match self.command {
            AccountSessionCommand::List(args) => Box::pin(args.invoke(executor)).await,
            AccountSessionCommand::Show(args) => Box::pin(args.invoke(executor)).await,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::account_cli::AccountCommand;
    use super::super::account_session_show_cli::AccountSessionShowCommand;
    use super::AccountSessionCommand;
    use crate::cli::Cli;
    use crate::cli::CloudTerrastodonCommand;
    use cloud_terrastodon_bmc_helix_types::BmcHelixServerName;
    use eyre::Result;

    #[test]
    fn helix_session_show_takes_the_server_selector() -> Result<()> {
        for server in [None, Some("support")] {
            let mut argv = vec!["account", "session", "show", "helix", "operator"];
            if let Some(server) = server {
                argv.extend(["--server", server]);
            }
            let parsed: Cli = figue::from_slice(&argv).into_result()?.get();
            let Some(CloudTerrastodonCommand::Account(account)) = parsed.command else {
                panic!("expected the account command");
            };
            let AccountCommand::Session(session) = account.command else {
                panic!("expected the account session command");
            };
            let AccountSessionCommand::Show(show) = session.command else {
                panic!("expected the account session show command");
            };
            let AccountSessionShowCommand::Helix(helix) = show.command;
            assert_eq!(helix.account.to_string(), "operator");
            assert_eq!(
                helix.server.as_ref().map(BmcHelixServerName::as_str),
                server
            );
        }
        assert!(
            figue::from_slice::<Cli>(&["account", "show", "operator", "--server", "support"])
                .into_result()
                .is_err()
        );
        Ok(())
    }
}
