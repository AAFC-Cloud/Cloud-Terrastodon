use crate::AzureAdminCorrespondenceAuditRequest;
use crate::AzureAuditReport;
use crate::AzureResourceTagAuditRequest;
use crate::AzureServicePrincipalPasswordAuditRequest;
use crate::AzureStorageAccountAuditRequest;
use crate::AzureUnknownPrincipalAuditRequest;
use crate::audit_azure;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureAuthenticationArgs;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_execution::ResolvedAuthenticationScope;
use cloud_terrastodon_execution::action_subspace_ref;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::SingleActionSubspace;
use eyre::Result;
use eyre::WrapErr;
use facet::Facet;
use facet::Shape;

/// Arguments for auditing Azure resources.
#[derive(Facet, Debug, Clone)]
pub struct AzureAuditArgs {
    #[facet(flatten)]
    pub authentication: AzureAuthenticationArgs,

    /// Invalidate the inventories used by every audit before reading fresh data.
    #[facet(figue::named, default)]
    pub clean: bool,
}

impl Operation for AzureAuditArgs {
    type Subspace = SingleActionSubspace;
    type Output = AzureAuditReport;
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
            &[],
            [
                action_subspace_ref::<AzureUnknownPrincipalAuditRequest>(
                    SingleActionSubspace::Default,
                ),
                action_subspace_ref::<AzureServicePrincipalPasswordAuditRequest>(
                    SingleActionSubspace::Default,
                ),
                action_subspace_ref::<AzureResourceTagAuditRequest>(SingleActionSubspace::Default),
                action_subspace_ref::<AzureAdminCorrespondenceAuditRequest>(
                    SingleActionSubspace::Default,
                ),
                action_subspace_ref::<AzureStorageAccountAuditRequest>(
                    SingleActionSubspace::Default,
                ),
            ],
        )
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move {
            let authentication = self.authentication.resolve(&executor).await?;
            audit_azure(authentication, self.clean, &executor).await
        })
    }
}

impl AzureAuditArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet_with_text(
            self.execute(executor).await?,
            AzureAuditReport::write_text,
        ))
    }
}

async fn prepare_azure_audit(
    args: &mut AzureAuditArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(executor)
        .await
        .wrap_err("resolving the standalone shell's Azure identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzureAuditArgs);
cloud_terrastodon_registry::register_operation!(AzureAuditArgs, cli);
cloud_terrastodon_app::register_cli_text_formatter!(
    AzureAuditArgs,
    AzureAuditReport,
    AzureAuditReport::write_text,
);
cloud_terrastodon_app::register_cli_prepare!(AzureAuditArgs, prepare_azure_audit);
