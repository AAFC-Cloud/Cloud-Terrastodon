use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureAuthenticationArgs;
use cloud_terrastodon_azure::EntraServicePrincipal;
use cloud_terrastodon_azure::EntraServicePrincipalListRequest;
use cloud_terrastodon_command::CancellationScope;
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
use std::io::Write;
use std::sync::Arc;
use tracing::info;

/// List Entra (Azure AD) service principals.
#[derive(Facet, Debug, Clone)]
pub struct AzureEntraSpListArgs {
    #[facet(flatten)]
    pub authentication: AzureAuthenticationArgs,
}

impl Operation for AzureEntraSpListArgs {
    type Subspace = SingleActionSubspace;
    type Output = Arc<Vec<Arc<EntraServicePrincipal>>>;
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
            [action_subspace_ref::<EntraServicePrincipalListRequest>(SingleActionSubspace::Default)],
        )
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move {
            let authentication = self.authentication.resolve(&executor).await?;
            info!("Fetching service principals");
            EntraServicePrincipalListRequest { authentication }
                .execute(&executor)
                .await
        })
    }
}

impl AzureEntraSpListArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet_with_text(
            self.execute(executor).await?,
            write_service_principals,
        ))
    }
}

fn write_service_principals(
    principals: &Arc<Vec<Arc<EntraServicePrincipal>>>,
    writer: &mut dyn Write,
    cancellation: &CancellationScope,
) -> Result<()> {
    for sp in principals.iter() {
        cancellation.bail_if_cancelled()?;
        writeln!(
            writer,
            "{} {:64} {} {}",
            sp.id,
            sp.display_name,
            sp.app_id,
            sp.service_principal_names.join(",")
        )?;
    }
    Ok(())
}

async fn prepare_entra_sp_list(
    args: &mut AzureEntraSpListArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(executor)
        .await
        .wrap_err("resolving the standalone shell's Azure identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzureEntraSpListArgs);
cloud_terrastodon_registry::register_operation!(
    AzureEntraSpListArgs,
    cli {
        ask_by_default: true,
    },
);
cloud_terrastodon_app::register_cli_prepare!(
    AzureEntraSpListArgs,
    prepare_entra_sp_list
);
cloud_terrastodon_app::register_cli_text_formatter!(
    AzureEntraSpListArgs,
    Arc<Vec<Arc<EntraServicePrincipal>>>,
    write_service_principals
);
