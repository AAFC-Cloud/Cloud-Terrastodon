use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureAuthenticationArgs;
use cloud_terrastodon_azure::AzurePolicySetDefinitionListRequest;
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
use eyre::ensure;
use facet::Facet;
use facet::Shape;
use nucleo::Config;
use nucleo::Matcher;
use nucleo::pattern::AtomKind;
use nucleo::pattern::CaseMatching;
use nucleo::pattern::Normalization;
use nucleo::pattern::Pattern;
use tracing::info;

/// Arguments for listing Azure policy set definitions.
#[derive(Facet, Debug, Clone)]
pub struct AzurePolicySetDefinitionListArgs {
    #[facet(flatten)]
    pub authentication: AzureAuthenticationArgs,
    /// Filter policy set definitions to those whose name satisfies the provided Nucleo fuzzy expression
    #[facet(figue::named)]
    pub name: Option<String>,
}

impl Operation for AzurePolicySetDefinitionListArgs {
    type Subspace = SingleActionSubspace;
    type Output = <AzurePolicySetDefinitionListRequest as ExecutableRequest>::Output;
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
            [action_subspace_ref::<AzurePolicySetDefinitionListRequest>(SingleActionSubspace::Default)],
        )
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move {
            let authentication = self.authentication.resolve(&executor).await?;
            info!("Fetching Azure policy set definitions...");
            let mut policy_set_definitions =
                AzurePolicySetDefinitionListRequest { authentication }
                    .execute(&executor)
                    .await?;
            info!(
                count = policy_set_definitions.len(),
                "Fetched Azure policy set definitions",
            );

            if let Some(name) = self.name.as_ref() {
                ensure!(!name.is_empty(), "The name pattern is required");
                let pattern = Pattern::new(
                    name,
                    CaseMatching::Smart,
                    Normalization::Smart,
                    AtomKind::Substring,
                );
                let mut matcher = Matcher::new(Config::DEFAULT);
                policy_set_definitions.retain(|policy_set_definition| {
                    !pattern
                        .match_list([policy_set_definition.name.as_str()], &mut matcher)
                        .is_empty()
                });
            }

            Ok(policy_set_definitions)
        })
    }
}

impl AzurePolicySetDefinitionListArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.execute(executor).await?))
    }
}

async fn prepare_policy_set_definition_list(
    args: &mut AzurePolicySetDefinitionListArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(executor)
        .await
        .wrap_err("resolving the standalone shell's Azure identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzurePolicySetDefinitionListArgs);
cloud_terrastodon_registry::register_operation!(
    AzurePolicySetDefinitionListArgs,
    cli {
        ask_by_default: true,
    },
);
cloud_terrastodon_app::register_cli_prepare!(
    AzurePolicySetDefinitionListArgs,
    prepare_policy_set_definition_list
);
