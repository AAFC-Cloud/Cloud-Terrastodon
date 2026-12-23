use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureDevOpsAuthenticationArgs;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildId;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildLog;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildLogGetRequest;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildLogId;
use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_azure_devops::AzureDevOpsProjectArgument;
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
use std::borrow::Cow;
use std::io::Write;
use std::sync::Arc;

/// Read an individual log from a pipeline run.
#[derive(Debug, Clone, Facet)]
pub struct AzureDevOpsBuildLogArgs {
    /// Build run ID from `build list`.
    #[facet(figue::positional, figue::label = "ID")]
    pub id: AzureDevOpsBuildId,
    /// Log ID from `build timeline`.
    #[facet(figue::named)]
    pub log_id: AzureDevOpsBuildLogId,
    /// Organization name or URL.
    #[facet(figue::named, figue::alias = "org")]
    pub organization: AzureDevOpsOrganizationUrl,
    /// Project ID or name.
    #[facet(figue::named)]
    pub project: AzureDevOpsProjectArgument<'static>,
    #[facet(flatten)]
    pub authentication: AzureDevOpsAuthenticationArgs,
    /// Refresh the cached log.
    #[facet(figue::named, default)]
    pub no_cache: bool,
}

impl Operation for AzureDevOpsBuildLogArgs {
    type Subspace = SingleActionSubspace;
    type Output = Arc<AzureDevOpsBuildLog>;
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
                action_subspace_ref::<AzureDevOpsBuildLogGetRequest<'static>>(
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
            let auth_selection = self
                .authentication
                .resolve(&self.organization, &executor)
                .await?;
            AzureDevOpsBuildLogGetRequest {
                org_url: Cow::Borrowed(&self.organization),
                project: self.project,
                auth_selection,
                build_id: self.id,
                log_id: self.log_id,
            }
            .execute(&executor)
            .with_invalidation(self.no_cache)
            .await
        })
    }
}

impl AzureDevOpsBuildLogArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet_with_text(
            self.execute(executor).await?,
            write_log,
        ))
    }
}

fn write_log(
    log: &Arc<AzureDevOpsBuildLog>,
    writer: &mut dyn Write,
    cancellation: &CancellationScope,
) -> Result<()> {
    // Keep the original text in structured output. Terminal output must not
    // execute control sequences embedded in a remote build log.
    for line in log.text.split_inclusive('\n') {
        cancellation.bail_if_cancelled()?;
        let mut plain = strip_ansi_escapes::strip_str(line);
        plain.retain(|c| !c.is_control() || c == '\t' || c == '\n');
        writer.write_all(plain.as_bytes())?;
    }
    Ok(())
}

async fn prepare_build_log(
    args: &mut AzureDevOpsBuildLogArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(&args.organization, executor)
        .await
        .wrap_err("resolving the standalone shell's Azure DevOps identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsBuildLogArgs);

cloud_terrastodon_registry::register_operation!(AzureDevOpsBuildLogArgs, cli);

cloud_terrastodon_app::register_cli_prepare!(AzureDevOpsBuildLogArgs, prepare_build_log);

cloud_terrastodon_app::register_cli_text_formatter!(
    AzureDevOpsBuildLogArgs,
    Arc<AzureDevOpsBuildLog>,
    write_log
);
