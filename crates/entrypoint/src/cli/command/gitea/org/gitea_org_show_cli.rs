use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_cli_types::CloudTerrastodonAccountArgument;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_execution::action_subspace_ref;
use cloud_terrastodon_gitea::GiteaOrganization;
use cloud_terrastodon_gitea::GiteaOrganizationArgument;
use cloud_terrastodon_gitea::GiteaOrganizationListRequest;
use cloud_terrastodon_gitea::GiteaTenantArgument;
use cloud_terrastodon_gitea::GiteaTenantArgumentExt;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::SingleActionSubspace;
use eyre::Result;
use eyre::bail;
use facet::Facet;
use facet::Shape;
use std::borrow::Cow;

#[derive(Facet, Debug, Clone)]
pub struct GiteaOrgShowArgs {
    /// Organization id or name.
    #[facet(figue::positional, proxy = String)]
    pub organization: GiteaOrganizationArgument<'static>,

    /// Tracked tenant URL or alias to query. Select an instance explicitly; account defaults do not select service scope.
    #[facet(figue::named, proxy = String)]
    pub tenant: GiteaTenantArgument<'static>,
    /// Account ID or alias for this instance; omission selects its configured default.
    #[facet(figue::named)]
    pub account: Option<CloudTerrastodonAccountArgument>,
}

impl Operation for GiteaOrgShowArgs {
    type Subspace = SingleActionSubspace;
    type Output = GiteaOrganization;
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
            [
                action_subspace_ref::<GiteaOrganizationListRequest<'static>>(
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
            let tenant = self.tenant.resolve(executor.cancellation()).await?;
            let account = self.account.as_ref().map(ToString::to_string);
            let account_id =
                executor.resolve_gitea_authentication(tenant.as_ref(), account.as_deref())?;
            let organizations = GiteaOrganizationListRequest {
                account_id,
                tenant: Cow::Borrowed(&tenant),
            }
            .execute(&executor)
            .await?;
            let mut matches = organizations
                .into_iter()
                .filter(|organization| self.organization.matches(organization))
                .collect::<Vec<_>>();
            match matches.len() {
                1 => Ok(matches.remove(0)),
                0 => {
                    bail!(
                        "No Gitea organization found matching '{}'.",
                        self.organization
                    );
                }
                _ => {
                    bail!(
                        "Multiple Gitea organizations matched '{}'. Please specify the numeric id.",
                        self.organization
                    );
                }
            }
        })
    }
}

impl GiteaOrgShowArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.execute(executor).await?))
    }
}

cloud_terrastodon_registry::register_thing!(GiteaOrgShowArgs);

cloud_terrastodon_registry::register_operation!(GiteaOrgShowArgs, cli);
