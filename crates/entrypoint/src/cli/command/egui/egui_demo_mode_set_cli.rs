use cloud_terrastodon_auth::CloudTerrastodonAccountStore;
use cloud_terrastodon_cli_types::CloudTerrastodonAccountArgument;
use cloud_terrastodon_command::CancellationScope;
use cloud_terrastodon_config::Config;
use cloud_terrastodon_config::EguiConfig;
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

/// Restrict the next GUI launch to the selected account and its tenant.
#[derive(Debug, Clone, Facet)]
pub struct EguiDemoModeSetArgs {
    /// Registered account UUID or unambiguous alias.
    #[facet(figue::positional)]
    pub account: CloudTerrastodonAccountArgument,
}

impl EguiDemoModeSetArgs {
    pub async fn invoke(self, cancellation: &CancellationScope) -> Result<()> {
        let account = CloudTerrastodonAccountStore::configured()
            .load()?
            .resolve(Some(&self.account), None)?
            .id;
        let mut config = EguiConfig::load().await?;
        config.set_demo_account(Some(account));
        cancellation
            .deferred("saving the GUI demo account", |_| config.save())
            .await
    }
}

impl Operation for EguiDemoModeSetArgs {
    type Subspace = SingleActionSubspace;
    type Output = ();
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
        ActionSubspaceSpec::leaf(&[Effect::Read, Effect::Write])
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move { self.invoke(executor.cancellation()).await })
    }
}

cloud_terrastodon_registry::register_thing!(EguiDemoModeSetArgs);

cloud_terrastodon_registry::register_operation!(
    EguiDemoModeSetArgs,
    cli {
        ask_by_default: true,
    },
);
