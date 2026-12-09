use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_cli_types::CloudTerrastodonAccountArgument;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_execution::action_subspace_ref;
use cloud_terrastodon_gitea::GiteaTenantArgument;
use cloud_terrastodon_gitea::GiteaTenantArgumentExt;
use cloud_terrastodon_gitea::GiteaUser;
use cloud_terrastodon_gitea::GiteaUserArgument;
use cloud_terrastodon_gitea::GiteaUserGetRequest;
use cloud_terrastodon_gitea::GiteaUserListRequest;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::SingleActionSubspace;
use eyre::Result;
use eyre::bail;
use facet::Facet;
use facet::Shape;
use std::borrow::Cow;

#[derive(Facet, Debug, Clone)]
pub struct GiteaUserShowArgs {
    /// User id or username.
    #[facet(figue::positional, proxy = String)]
    pub user: GiteaUserArgument<'static>,

    /// Tracked tenant URL or alias to query. Select an instance explicitly; account defaults do not select service scope.
    #[facet(figue::named, proxy = String)]
    pub tenant: GiteaTenantArgument<'static>,
    /// Account ID or alias for this instance; omission selects its configured default.
    #[facet(figue::named)]
    pub account: Option<CloudTerrastodonAccountArgument>,
}

impl Operation for GiteaUserShowArgs {
    type Subspace = SingleActionSubspace;
    type Output = GiteaUser;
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
                action_subspace_ref::<GiteaUserGetRequest<'static>>(SingleActionSubspace::Default),
                action_subspace_ref::<GiteaUserListRequest<'static>>(SingleActionSubspace::Default),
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
            let user = match &self.user {
                GiteaUserArgument::Username(username) => {
                    GiteaUserGetRequest {
                        account_id,
                        tenant: Cow::Borrowed(&tenant),
                        username: Cow::Borrowed(username.as_ref()),
                    }
                    .execute(&executor)
                    .await?
                }
                GiteaUserArgument::Id(_) => {
                    let users = GiteaUserListRequest {
                        account_id,
                        tenant: Cow::Borrowed(&tenant),
                    }
                    .execute(&executor)
                    .await?;
                    let matches = users
                        .into_iter()
                        .filter(|user| self.user.matches(user))
                        .collect::<Vec<_>>();
                    match matches.as_slice() {
                        [user] => user.clone(),
                        [] => {
                            bail!("No Gitea user found matching '{}'.", self.user);
                        }
                        _ => {
                            bail!(
                                "Multiple Gitea users matched '{}'. Please specify the numeric id.",
                                self.user
                            );
                        }
                    }
                }
            };

            Ok(user)
        })
    }
}

impl GiteaUserShowArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.execute(executor).await?))
    }
}

cloud_terrastodon_registry::register_thing!(GiteaUserShowArgs);

cloud_terrastodon_registry::register_operation!(
    GiteaUserShowArgs,
    cli {
        ask_by_default: true,
    },
);
