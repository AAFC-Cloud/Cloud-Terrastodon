use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureAuthenticationArgs;
use cloud_terrastodon_azure::EntraGroupId;
use cloud_terrastodon_azure::EntraGroupMemberAddRequest;
use cloud_terrastodon_azure::EntraPrincipalId;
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
use tracing::info;

/// Add a member to an Entra (Azure AD) group.
#[derive(Facet, Debug, Clone)]
pub struct AzureEntraGroupMemberAddArgs {
    #[facet(flatten)]
    pub authentication: AzureAuthenticationArgs,
    /// Entra group id (GUID).
    #[facet(figue::named, proxy = String)]
    pub group_id: EntraGroupId,

    /// Principal id to add to the group (user/service-principal/group GUID).
    #[facet(figue::named, proxy = String)]
    pub member_id: EntraPrincipalId,
}

impl AzureEntraGroupMemberAddArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        self.execute(executor).await?;
        Ok(CliOutput::none())
    }
}

impl Operation for AzureEntraGroupMemberAddArgs {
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
            &[],
            [action_subspace_ref::<EntraGroupMemberAddRequest>(SingleActionSubspace::Default)],
        )
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move {
            let authentication = self.authentication.resolve(&executor).await?;
            EntraGroupMemberAddRequest {
                authentication,
                group_id: self.group_id,
                member_id: self.member_id,
            }
            .execute(&executor)
            .await?;
            info!(group_id = %self.group_id, member_id = %self.member_id, "Added member to group");
            Ok(())
        })
    }
}

async fn prepare_entra_group_member_add(
    args: &mut AzureEntraGroupMemberAddArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(executor)
        .await
        .wrap_err("resolving the standalone shell's Azure identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzureEntraGroupMemberAddArgs);
cloud_terrastodon_registry::register_operation!(
    AzureEntraGroupMemberAddArgs,
    cli {
        ask_by_default: true,
    },
);
cloud_terrastodon_app::register_cli_prepare!(
    AzureEntraGroupMemberAddArgs,
    prepare_entra_group_member_add
);
