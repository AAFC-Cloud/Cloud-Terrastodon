use cloud_terrastodon_auth_cli::AzureDevOpsAuthenticationArgs;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildFolderPathArgument;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildFolderPruneReport;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildFolderPruneRequest;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildFolderPruneSubspace;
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
use color_eyre::owo_colors::OwoColorize;
use color_eyre::owo_colors::Stream;
use color_eyre::owo_colors::Style;
use eyre::Result;
use facet::Facet;
use facet::Shape;
use std::borrow::Cow;
use std::io::Write;

/// Remove empty build definition folders after fresh checks.
/// Azure DevOps folder deletion cascades to definitions and builds. Requires
/// visibility of every definition and no concurrent pipeline or folder edits.
#[derive(Debug, Clone, Facet)]
pub struct AzureDevOpsBuildDefinitionFolderPruneArgs {
    /// Organization name or URL.
    #[facet(figue::named, figue::alias = "org")]
    pub organization: AzureDevOpsOrganizationUrl,
    /// Explicit project ID, name, or `default`; a project selector is required.
    #[facet(figue::named)]
    pub project: AzureDevOpsProjectArgument<'static>,
    #[facet(flatten)]
    pub authentication: AzureDevOpsAuthenticationArgs,
    /// Restrict pruning to this folder and its descendants. Root is preserved.
    #[facet(figue::named)]
    pub path: Option<AzureDevOpsBuildFolderPathArgument>,
    /// Show which empty folders would be deleted.
    #[facet(figue::named, default = false)]
    pub dry_run: bool,
}

impl Operation for AzureDevOpsBuildDefinitionFolderPruneArgs {
    type Subspace = AzureDevOpsBuildFolderPruneSubspace;
    type Output = AzureDevOpsBuildFolderPruneReport;
    type Error = eyre::Report;

    const OPERATION_SHAPE: &'static Shape = Self::SHAPE;

    fn inspect_arguments<F, R>(&self, inspect: F) -> R
    where
        F: FnOnce(Peek<'_, '_>) -> R,
    {
        inspect(Peek::new(self))
    }

    fn subspace(&self) -> Self::Subspace {
        if self.dry_run {
            AzureDevOpsBuildFolderPruneSubspace::DryRun
        } else {
            AzureDevOpsBuildFolderPruneSubspace::Prune
        }
    }

    fn subspace_spec(subspace: Self::Subspace) -> ActionSubspaceSpec {
        ActionSubspaceSpec::new(
            &[],
            [action_subspace_ref::<
                AzureDevOpsBuildFolderPruneRequest<'static>,
            >(subspace)],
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
            AzureDevOpsBuildFolderPruneRequest {
                org_url: Cow::Borrowed(&self.organization),
                project: self.project,
                auth_selection,
                path: self.path.map(AzureDevOpsBuildFolderPathArgument::into_path),
                dry_run: self.dry_run,
            }
            .execute(&executor)
            .await
        })
    }
}

async fn prepare_build_folder_prune(
    args: &mut AzureDevOpsBuildDefinitionFolderPruneArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(&args.organization, executor)
        .await
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsBuildDefinitionFolderPruneArgs);

cloud_terrastodon_registry::register_operation!(AzureDevOpsBuildDefinitionFolderPruneArgs, cli);

cloud_terrastodon_app::register_cli_prepare!(
    AzureDevOpsBuildDefinitionFolderPruneArgs,
    prepare_build_folder_prune
);

cloud_terrastodon_app::register_cli_text_formatter!(
    AzureDevOpsBuildDefinitionFolderPruneArgs,
    AzureDevOpsBuildFolderPruneReport,
    write_prune_report
);

fn write_prune_report(
    report: &AzureDevOpsBuildFolderPruneReport,
    writer: &mut dyn Write,
    cancellation: &CancellationScope,
) -> Result<()> {
    let heading = if report.dry_run {
        "Build definition folder prune (dry run)"
    } else {
        "Build definition folder prune"
    };
    writeln!(
        writer,
        "{}",
        heading.if_supports_color(Stream::Stdout, |text| text
            .style(Style::new().cyan().bold()))
    )?;
    let (action, action_style, paths) = if report.dry_run {
        ("Would delete", Style::new().yellow(), &report.candidates)
    } else {
        ("Deleted", Style::new().green(), &report.deleted)
    };
    for path in paths {
        cancellation.bail_if_cancelled()?;
        writeln!(
            writer,
            "  {}  {}",
            action.if_supports_color(Stream::Stdout, |text| text.style(action_style)),
            path.as_str()
                .if_supports_color(Stream::Stdout, |text| text.bold())
        )?;
    }
    for skipped in &report.skipped {
        cancellation.bail_if_cancelled()?;
        writeln!(
            writer,
            "  {}  {}: {}",
            "Skipped".if_supports_color(Stream::Stdout, |text| text.yellow()),
            skipped
                .path
                .as_str()
                .if_supports_color(Stream::Stdout, |text| text.bold()),
            skipped
                .reason
                .as_str()
                .if_supports_color(Stream::Stdout, |text| text.dimmed())
        )?;
    }
    if paths.is_empty() && report.skipped.is_empty() {
        writeln!(
            writer,
            "  {}",
            "No empty folders found.".if_supports_color(Stream::Stdout, |text| text.dimmed())
        )?;
    }
    Ok(())
}
