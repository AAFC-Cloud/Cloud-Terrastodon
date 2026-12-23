use crate::build::output;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureDevOpsAuthenticationArgs;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildDefinitionListRequest;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildDefinitionReference;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildFolderPathArgument;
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
use color_eyre::owo_colors::OwoColorize;
use color_eyre::owo_colors::Stream;
use color_eyre::owo_colors::Style;
use eyre::Result;
use eyre::WrapErr;
use facet::Facet;
use facet::Shape;
use std::borrow::Cow;
use std::io::Write;
use std::sync::Arc;

/// List pipeline definitions matching the supplied filters.
#[derive(Debug, Clone, Facet)]
pub struct AzureDevOpsBuildDefinitionListArgs {
    /// Organization name or URL.
    #[facet(figue::named, figue::alias = "org")]
    pub organization: AzureDevOpsOrganizationUrl,
    /// Project ID or name.
    #[facet(figue::named)]
    pub project: AzureDevOpsProjectArgument<'static>,
    #[facet(flatten)]
    pub authentication: AzureDevOpsAuthenticationArgs,
    /// Refresh cached results before listing definitions.
    #[facet(
        figue::named,
        figue::alias = "skip-cache",
        figue::alias = "clean",
        default = false
    )]
    pub no_cache: bool,
    /// Filter by definition name or name pattern.
    #[facet(figue::named)]
    pub name: Option<String>,
    /// Filter by definition folder path.
    #[facet(figue::named)]
    pub path: Option<AzureDevOpsBuildFolderPathArgument>,
    /// Include each definition's latest build and latest completed build.
    #[facet(figue::named, default)]
    pub include_latest_builds: bool,
}

impl Operation for AzureDevOpsBuildDefinitionListArgs {
    type Subspace = SingleActionSubspace;
    type Output = Vec<Arc<AzureDevOpsBuildDefinitionReference>>;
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
                AzureDevOpsBuildDefinitionListRequest<'static>,
            >(SingleActionSubspace::Default)],
        )
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move {
            let path = self.path.map(AzureDevOpsBuildFolderPathArgument::into_path);
            let auth_selection = self
                .authentication
                .resolve(&self.organization, &executor)
                .await?;
            AzureDevOpsBuildDefinitionListRequest {
                org_url: Cow::Borrowed(&self.organization),
                project: (self.project),
                auth_selection,
                name: (self.name),
                path: (path),
                include_latest_builds: self.include_latest_builds,
            }
            .execute(&executor)
            .with_invalidation(self.no_cache)
            .await
        })
    }
}

impl AzureDevOpsBuildDefinitionListArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet_with_text(
            self.execute(executor).await?,
            write_definitions,
        ))
    }
}

async fn prepare_build_definition_list(
    args: &mut AzureDevOpsBuildDefinitionListArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(&args.organization, executor)
        .await
        .wrap_err("resolving the standalone shell's Azure DevOps identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsBuildDefinitionListArgs);

cloud_terrastodon_registry::register_operation!(AzureDevOpsBuildDefinitionListArgs, cli);

cloud_terrastodon_app::register_cli_prepare!(
    AzureDevOpsBuildDefinitionListArgs,
    prepare_build_definition_list
);

cloud_terrastodon_app::register_cli_text_formatter!(
    AzureDevOpsBuildDefinitionListArgs,
    Vec<Arc<AzureDevOpsBuildDefinitionReference>>,
    write_definitions
);

#[allow(clippy::ptr_arg)]
fn write_definitions(
    definitions: &Vec<Arc<AzureDevOpsBuildDefinitionReference>>,
    writer: &mut dyn Write,
    cancellation: &CancellationScope,
) -> Result<()> {
    if definitions.is_empty() {
        writeln!(writer, "No build definitions found.")?;
        return Ok(());
    }
    writeln!(
        writer,
        "{} ({})",
        "Build definitions".if_supports_color(Stream::Stdout, |text| text
            .style(Style::new().cyan().bold())),
        definitions.len()
    )?;
    for definition in definitions {
        cancellation.bail_if_cancelled()?;
        write!(
            writer,
            "  {}  {}  {}",
            definition
                .id
                .if_supports_color(Stream::Stdout, |id| id.green()),
            output::terminal_text(definition.name.as_str())
                .if_supports_color(Stream::Stdout, |text| text.bold()),
            output::terminal_text(definition.path.as_str())
                .if_supports_color(Stream::Stdout, |text| text.dimmed())
        )?;
        if let Some(build) = &definition.latest_build {
            write!(writer, "  Last run {}", build.queue_time)?;
        }
        writeln!(writer)?;
    }
    Ok(())
}
