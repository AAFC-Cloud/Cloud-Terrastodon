use crate::build::output;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureDevOpsAuthenticationArgs;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildDefinitionId;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildDefinitionYaml;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildDefinitionYamlGetRequest;
use cloud_terrastodon_azure_devops::AzureDevOpsGitBranchName;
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

/// Read a pipeline's configured YAML file from Azure Repos Git.
#[derive(Debug, Clone, Facet)]
pub struct AzureDevOpsBuildDefinitionYamlArgs {
    /// Build definition ID.
    #[facet(figue::positional, figue::label = "ID")]
    pub id: AzureDevOpsBuildDefinitionId,
    /// Organization name or URL.
    #[facet(figue::named, figue::alias = "org")]
    pub organization: AzureDevOpsOrganizationUrl,
    /// Project ID or name.
    #[facet(figue::named)]
    pub project: AzureDevOpsProjectArgument<'static>,
    #[facet(flatten)]
    pub authentication: AzureDevOpsAuthenticationArgs,
    /// Git branch. Defaults to the pipeline's configured branch or the repository default.
    #[facet(figue::named)]
    pub branch: Option<AzureDevOpsGitBranchName>,
    /// Refresh the definition and the file before reading.
    #[facet(figue::named, default)]
    pub no_cache: bool,
}

impl Operation for AzureDevOpsBuildDefinitionYamlArgs {
    type Subspace = SingleActionSubspace;
    type Output = AzureDevOpsBuildDefinitionYaml;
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
            [action_subspace_ref::<
                AzureDevOpsBuildDefinitionYamlGetRequest<'static>,
            >(SingleActionSubspace::Default)],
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
            AzureDevOpsBuildDefinitionYamlGetRequest {
                org_url: Cow::Borrowed(&self.organization),
                project: self.project,
                auth_selection,
                definition_id: self.id,
                branch: self.branch,
                refresh: self.no_cache,
            }
            .execute(&executor)
            .await
        })
    }
}

impl AzureDevOpsBuildDefinitionYamlArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet_with_text(
            self.execute(executor).await?,
            write_yaml,
        ))
    }
}

fn write_yaml(
    file: &AzureDevOpsBuildDefinitionYaml,
    writer: &mut dyn Write,
    cancellation: &CancellationScope,
) -> Result<()> {
    // Preserve YAML indentation and newlines while preventing terminal control sequences.
    for line in file.content.split_inclusive('\n') {
        cancellation.bail_if_cancelled()?;
        let clean = output::terminal_text(
            line.strip_suffix('\n')
                .unwrap_or(line)
                .trim_end_matches('\r'),
        );
        writer.write_all(clean.as_bytes())?;
        if line.ends_with('\n') {
            writer.write_all(b"\n")?;
        }
    }
    Ok(())
}

async fn prepare_build_definition_yaml(
    args: &mut AzureDevOpsBuildDefinitionYamlArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(&args.organization, executor)
        .await
        .wrap_err("resolving the standalone shell's Azure DevOps identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsBuildDefinitionYamlArgs);

cloud_terrastodon_registry::register_operation!(AzureDevOpsBuildDefinitionYamlArgs, cli);

cloud_terrastodon_app::register_cli_prepare!(
    AzureDevOpsBuildDefinitionYamlArgs,
    prepare_build_definition_yaml
);

cloud_terrastodon_app::register_cli_text_formatter!(
    AzureDevOpsBuildDefinitionYamlArgs,
    AzureDevOpsBuildDefinitionYaml,
    write_yaml
);
