use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureAuthenticationArgs;
use cloud_terrastodon_azure::AzurePolicyDefinitionListRequest;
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

/// Arguments for listing Azure policy definitions.
#[derive(Facet, Debug, Clone)]
pub struct AzurePolicyDefinitionListArgs {
    #[facet(flatten)]
    pub authentication: AzureAuthenticationArgs,
    /// Filter policy definitions to those whose name satisfies the provided Nucleo fuzzy expression
    #[facet(figue::named)]
    pub name: Option<String>,
    /// Filter policy definitions to those whose parameter names satisfy all of the provided Nucleo fuzzy expressions
    #[facet(figue::named)]
    pub param_name: Option<Vec<String>>,
}

impl Operation for AzurePolicyDefinitionListArgs {
    type Subspace = SingleActionSubspace;
    type Output = <AzurePolicyDefinitionListRequest as ExecutableRequest>::Output;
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
            [action_subspace_ref::<AzurePolicyDefinitionListRequest>(SingleActionSubspace::Default)],
        )
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move {
            let authentication = self.authentication.resolve(&executor).await?;
            info!("Fetching Azure policy definitions...");
            let mut policy_definitions = AzurePolicyDefinitionListRequest { authentication }
                .execute(&executor)
                .await?;
            info!(
                count = policy_definitions.len(),
                "Fetched Azure policy definitions",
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
                policy_definitions.retain(|policy_definition| {
                    !pattern
                        .match_list([policy_definition.name.as_str()], &mut matcher)
                        .is_empty()
                });
            }

            if let Some(param_names) = self.param_name.as_ref() {
                let mut patterns = Vec::with_capacity(param_names.len());
                for pattern in param_names {
                    patterns.push(Pattern::new(
                        pattern,
                        CaseMatching::Smart,
                        Normalization::Smart,
                        AtomKind::Substring,
                    ));
                }
                ensure!(!patterns.is_empty(), "At least one pattern is required");
                let mut matcher = Matcher::new(Config::DEFAULT);
                policy_definitions.retain(|policy_definition| {
                    let Some(parameters) = &policy_definition.parameters else {
                        return false;
                    };
                    for pattern in &patterns {
                        let matches = pattern.match_list(parameters.keys(), &mut matcher);
                        if matches.is_empty() {
                            return false;
                        }
                    }
                    true
                });
            }

            Ok(policy_definitions)
        })
    }
}

impl AzurePolicyDefinitionListArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.execute(executor).await?))
    }
}

async fn prepare_policy_definition_list(
    args: &mut AzurePolicyDefinitionListArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(executor)
        .await
        .wrap_err("resolving the standalone shell's Azure identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzurePolicyDefinitionListArgs);
cloud_terrastodon_registry::register_operation!(
    AzurePolicyDefinitionListArgs,
    cli {
        ask_by_default: true,
    },
);
cloud_terrastodon_app::register_cli_prepare!(
    AzurePolicyDefinitionListArgs,
    prepare_policy_definition_list
);
