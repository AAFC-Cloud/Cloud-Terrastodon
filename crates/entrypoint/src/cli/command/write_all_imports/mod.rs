use crate::noninteractive::write_imports_for_all_resource_groups;
use crate::noninteractive::write_imports_for_all_role_assignments;
use crate::noninteractive::write_imports_for_all_security_groups;
use cloud_terrastodon_auth_cli::AzureAuthenticationArgs;
use cloud_terrastodon_azure::AzureResourceGroupListRequest;
use cloud_terrastodon_azure::AzureRoleAssignmentListRequest;
use cloud_terrastodon_azure::AzureSubscriptionListRequest;
use cloud_terrastodon_azure::EntraSecurityGroupListRequest;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_execution::ResolvedAuthenticationScope;
use cloud_terrastodon_execution::action_subspace_ref;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::SingleActionSubspace;
use eyre::Result;
use eyre::WrapErr;
use facet::Facet;
use facet::Shape;

/// Write Terraform import definitions for all supported resources.
#[derive(Facet, Debug, Clone, Default)]
pub struct WriteAllImportsArgs {
    #[facet(flatten)]
    pub authentication: AzureAuthenticationArgs,
}

impl WriteAllImportsArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<()> {
        let authentication = self.authentication.resolve(executor).await?;
        write_imports_for_all_resource_groups(&authentication, executor).await?;
        write_imports_for_all_security_groups(&authentication, executor).await?;
        write_imports_for_all_role_assignments(&authentication, executor).await?;
        Ok(())
    }
}

impl Operation for WriteAllImportsArgs {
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
        ActionSubspaceSpec::new(
            &[Effect::Read, Effect::Write],
            [
                action_subspace_ref::<AzureSubscriptionListRequest>(SingleActionSubspace::Default),
                action_subspace_ref::<AzureResourceGroupListRequest>(SingleActionSubspace::Default),
                action_subspace_ref::<EntraSecurityGroupListRequest>(SingleActionSubspace::Default),
                action_subspace_ref::<AzureRoleAssignmentListRequest>(SingleActionSubspace::Default),
            ],
        )
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move { Self::invoke(self, &executor).await })
    }
}

async fn prepare_write_all_imports(
    args: &mut WriteAllImportsArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(executor)
        .await
        .wrap_err("resolving the standalone shell's Azure identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(WriteAllImportsArgs);
cloud_terrastodon_registry::register_operation!(
    WriteAllImportsArgs,
    cli {
        ask_by_default: true,
    },
);
cloud_terrastodon_app::register_cli_prepare!(WriteAllImportsArgs, prepare_write_all_imports);
