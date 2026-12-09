use crate::resolve_bmc_helix_account::resolve_bmc_helix_account;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountArgument;
use cloud_terrastodon_bmc_helix::BmcHelixWorkOrderGetRequest;
use cloud_terrastodon_bmc_helix_types::BmcHelixServerName;
use cloud_terrastodon_bmc_helix_types::BmcHelixWorkOrder;
use cloud_terrastodon_bmc_helix_types::BmcHelixWorkOrderId;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_execution::action_subspace_ref;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::SingleActionSubspace;
use eyre::Result;
use facet::Facet;
use facet::Shape;
use std::sync::Arc;

#[derive(Debug, Clone, Facet)]
pub struct BmcHelixWorkOrderShowArgs {
    /// Work order ID.
    #[facet(figue::positional, figue::label = "ID")]
    pub work_order_id: BmcHelixWorkOrderId,
    /// Tracked server name. Omit to use the configured default server.
    #[facet(figue::named)]
    pub server: Option<BmcHelixServerName>,
    /// Account ID or alias. Omit to use the server's configured default account.
    #[facet(figue::named)]
    pub account: Option<CloudTerrastodonAccountArgument>,
    /// Fetch fresh results.
    #[facet(figue::named, default)]
    pub no_cache: bool,
}

impl BmcHelixWorkOrderShowArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(
            self.execute(executor).invoke_approved_root().await?,
        ))
    }
}

impl Operation for BmcHelixWorkOrderShowArgs {
    type Subspace = SingleActionSubspace;
    type Output = Arc<BmcHelixWorkOrder>;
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
        ActionSubspaceSpec::new(
            &[Effect::Read],
            [action_subspace_ref::<BmcHelixWorkOrderGetRequest>(SingleActionSubspace::Default)],
        )
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move {
            let (server, account_id) =
                resolve_bmc_helix_account(self.server.as_ref(), self.account.as_ref())?;
            BmcHelixWorkOrderGetRequest {
                server: server.url,
                account_id,
                work_order_id: self.work_order_id,
            }
            .execute(&executor)
            .with_invalidation(self.no_cache)
            .await
        })
    }
}

cloud_terrastodon_registry::register_thing!(BmcHelixWorkOrderShowArgs);

cloud_terrastodon_registry::register_operation!(
    BmcHelixWorkOrderShowArgs,
    cli {
        ask_by_default: true,
    },
);
