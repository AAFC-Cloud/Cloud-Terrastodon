use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_cli_types::CloudTerrastodonAccountArgument;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_execution::action_subspace_ref;
use cloud_terrastodon_execution::legacy_request_subspace_ref;
use cloud_terrastodon_gitea::GiteaRepo;
use cloud_terrastodon_gitea::GiteaRepoArgument;
use cloud_terrastodon_gitea::GiteaRepoGetByIdRequest;
use cloud_terrastodon_gitea::GiteaRepoGetRequest;
use cloud_terrastodon_gitea::GiteaRepoListRequest;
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
pub struct GiteaRepoShowArgs {
    /// Repository id, full name, or name.
    #[facet(figue::positional, proxy = String)]
    pub repo: GiteaRepoArgument<'static>,

    /// Tracked tenant URL or alias to query. Select an instance explicitly; account defaults do not select service scope.
    #[facet(figue::named, proxy = String)]
    pub tenant: GiteaTenantArgument<'static>,
    /// Account ID or alias for this instance; omission selects its configured default.
    #[facet(figue::named)]
    pub account: Option<CloudTerrastodonAccountArgument>,
}

impl Operation for GiteaRepoShowArgs {
    type Subspace = SingleActionSubspace;
    type Output = GiteaRepo;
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
                legacy_request_subspace_ref::<GiteaRepoGetByIdRequest<'static>>(),
                legacy_request_subspace_ref::<GiteaRepoGetRequest<'static>>(),
                action_subspace_ref::<GiteaRepoListRequest<'static>>(SingleActionSubspace::Default),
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
            let repository = match &self.repo {
                GiteaRepoArgument::Id(repo_id) => {
                    GiteaRepoGetByIdRequest {
                        account_id,
                        tenant: Cow::Borrowed(&tenant),
                        repo_id: (*repo_id.as_ref()),
                    }
                    .execute(&executor)
                    .await?
                }
                GiteaRepoArgument::FullName(full_name) => {
                    GiteaRepoGetRequest {
                        account_id,
                        tenant: Cow::Borrowed(&tenant),
                        repo_full_name: Cow::Borrowed(full_name.as_ref()),
                    }
                    .execute(&executor)
                    .await?
                }
                GiteaRepoArgument::Name(_) => {
                    let repositories = GiteaRepoListRequest {
                        account_id,
                        tenant: Cow::Borrowed(&tenant),
                    }
                    .execute(&executor)
                    .await?;
                    let matches = repositories
                        .into_iter()
                        .filter(|repo| self.repo.matches(repo))
                        .collect::<Vec<_>>();
                    match matches.as_slice() {
                        [repo] => repo.clone(),
                        [] => {
                            bail!("No Gitea repository found matching '{}'.", self.repo);
                        }
                        _ => {
                            bail!(
                                "Multiple Gitea repositories matched '{}'. Please specify the numeric id or owner/repo.",
                                self.repo
                            );
                        }
                    }
                }
            };
            Ok(repository)
        })
    }
}

impl GiteaRepoShowArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.execute(executor).await?))
    }
}

cloud_terrastodon_registry::register_thing!(GiteaRepoShowArgs);

cloud_terrastodon_registry::register_operation!(
    GiteaRepoShowArgs,
    cli {
        ask_by_default: true,
    },
);
