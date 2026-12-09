use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth::BmcHelixAccountSession;
use cloud_terrastodon_auth::CloudTerrastodonAccountStore;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountArgument;
use cloud_terrastodon_bmc_helix::BmcHelixServerStore;
use cloud_terrastodon_bmc_helix_types::BmcHelixServerName;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::SingleActionSubspace;
use eyre::Result;
use facet::Facet;
use facet::Shape;

/// Show the selected account's recorded sign-in state on a Helix server.
#[derive(Debug, Clone, Facet)]
pub struct AccountSessionShowHelixArgs {
    /// Helix account UUID or alias.
    #[facet(figue::positional)]
    pub account: CloudTerrastodonAccountArgument,
    /// BMC Helix server name. Omit to use the configured default server.
    #[facet(figue::named)]
    pub server: Option<BmcHelixServerName>,
}

impl AccountSessionShowHelixArgs {
    fn show_session(self, executor: &CloudTerrastodonExecutor) -> Result<BmcHelixAccountSession> {
        let store = CloudTerrastodonAccountStore::configured();
        let catalogue = match executor.account_scope() {
            Some(scope) => {
                scope.validate_argument(&self.account)?;
                store.load_for_account(scope.account_id())?
            }
            None => store.load()?,
        };
        let server = BmcHelixServerStore::configured().get(self.server.as_ref())?;
        let account = catalogue.resolve_bmc_helix(&server.url, Some(&self.account))?;
        let session = catalogue.bmc_helix_session(account.id, &server.url);
        Ok(BmcHelixAccountSession {
            account_id: account.id,
            server: server.url,
            session,
        })
    }

    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.show_session(executor)?))
    }
}

impl Operation for AccountSessionShowHelixArgs {
    type Subspace = SingleActionSubspace;
    type Output = BmcHelixAccountSession;
    type Error = eyre::Report;

    const OPERATION_SHAPE: &'static Shape = Self::SHAPE;

    fn inspect_arguments<F, R>(&self, inspect: F) -> R
    where
        F: FnOnce(Peek<'_, '_>) -> R,
    {
        inspect(Peek::new(self))
    }

    fn subspace(&self) -> Self::Subspace {
        SingleActionSubspace::Default
    }

    fn subspace_spec(_subspace: Self::Subspace) -> ActionSubspaceSpec {
        ActionSubspaceSpec::leaf(&[Effect::Read])
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move { self.show_session(&executor) })
    }
}

cloud_terrastodon_registry::register_thing!(AccountSessionShowHelixArgs);

cloud_terrastodon_registry::register_operation!(
    AccountSessionShowHelixArgs,
    cli {
        ask_by_default: true,
    },
);
