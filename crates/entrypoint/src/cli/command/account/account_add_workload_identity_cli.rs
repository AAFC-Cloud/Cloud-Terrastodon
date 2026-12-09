use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth::CloudTerrastodonAccountStore;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountAlias;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountCredential;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountProfile;
use cloud_terrastodon_azure::AzureTenantArgument;
use cloud_terrastodon_azure::AzureTenantArgumentExt;
use cloud_terrastodon_azure::EntraApplicationClientId;
use cloud_terrastodon_command::CancellationScope;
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
use std::path::PathBuf;
/// Register a named Entra credential source under an explicit tenant.
#[derive(Debug, Clone, Facet)]
pub struct AccountAddWorkloadIdentityArgs {
    #[facet(figue::named, proxy = String)]
    pub name: CloudTerrastodonAccountAlias,
    #[facet(figue::named)]
    pub tenant: AzureTenantArgument<'static>,
    #[facet(figue::named, proxy = String)]
    pub client_id: EntraApplicationClientId,
    #[facet(figue::named)]
    pub assertion_file: PathBuf,
}
impl AccountAddWorkloadIdentityArgs {
    async fn add_account(
        self,
        cancellation: &CancellationScope,
    ) -> Result<CloudTerrastodonAccountProfile> {
        CloudTerrastodonAccountStore::configured()
            .add(
                self.name,
                CloudTerrastodonAccountCredential::WorkloadIdentity {
                    tenant_id: self.tenant.resolve(cancellation).await?,
                    client_id: self.client_id,
                    assertion_file: std::path::absolute(self.assertion_file)?.try_into()?,
                },
                cancellation,
            )
            .await
    }

    pub async fn invoke(self, cancellation: &CancellationScope) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.add_account(cancellation).await?))
    }
}

impl Operation for AccountAddWorkloadIdentityArgs {
    type Subspace = SingleActionSubspace;
    type Output = CloudTerrastodonAccountProfile;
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
        Box::pin(async move { self.add_account(executor.cancellation()).await })
    }
}

cloud_terrastodon_registry::register_thing!(AccountAddWorkloadIdentityArgs);

cloud_terrastodon_registry::register_operation!(
    AccountAddWorkloadIdentityArgs,
    cli {
        ask_by_default: true,
    },
);
