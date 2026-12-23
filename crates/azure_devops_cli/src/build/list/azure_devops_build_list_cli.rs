use crate::build::output;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureDevOpsAuthenticationArgs;
use cloud_terrastodon_azure_devops::AzureDevOpsBuild;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildDefinitionId;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildListLimit;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildListRequest;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildResult;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildStatus;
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

/// List the latest build runs matching the supplied filters.
#[derive(Debug, Clone, Facet)]
pub struct AzureDevOpsBuildListArgs {
    /// Organization name or URL.
    #[facet(figue::named, figue::alias = "org")]
    pub organization: AzureDevOpsOrganizationUrl,
    /// Project ID or name.
    #[facet(figue::named)]
    pub project: AzureDevOpsProjectArgument<'static>,
    #[facet(flatten)]
    pub authentication: AzureDevOpsAuthenticationArgs,
    /// Refresh cached results before listing builds.
    #[facet(
        figue::named,
        figue::alias = "skip-cache",
        figue::alias = "clean",
        default = false
    )]
    pub no_cache: bool,
    /// Definition ID to filter by. Repeat to include multiple definitions.
    #[facet(figue::named, default)]
    pub definition: Vec<AzureDevOpsBuildDefinitionId>,
    /// Filter by API status, such as completed, inProgress, or notStarted.
    #[facet(figue::named)]
    pub status: Option<AzureDevOpsBuildStatus>,
    /// Filter by API result, such as succeeded, partiallySucceeded, or failed.
    #[facet(figue::named)]
    pub result: Option<AzureDevOpsBuildResult>,
    /// Filter by branch, such as refs/heads/main.
    #[facet(figue::named)]
    pub branch: Option<String>,
    /// Positive maximum number of recent builds to return. Defaults to 100.
    #[facet(figue::named, figue::alias = "top", default = AzureDevOpsBuildListLimit::DEFAULT)]
    pub limit: AzureDevOpsBuildListLimit,
}

impl Operation for AzureDevOpsBuildListArgs {
    type Subspace = SingleActionSubspace;
    type Output = Vec<Arc<AzureDevOpsBuild>>;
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
            [action_subspace_ref::<AzureDevOpsBuildListRequest<'static>>(
                SingleActionSubspace::Default,
            )],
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
            AzureDevOpsBuildListRequest {
                org_url: Cow::Borrowed(&self.organization),
                project: (self.project),
                auth_selection,
                definitions: (self.definition),
                status: (self.status),
                result: (self.result),
                branch: (self.branch),
                limit: (Some(self.limit)),
            }
            .execute(&executor)
            .with_invalidation(self.no_cache)
            .await
        })
    }
}

impl AzureDevOpsBuildListArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet_with_text(
            self.execute(executor).await?,
            write_builds,
        ))
    }
}

async fn prepare_build_list(
    args: &mut AzureDevOpsBuildListArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(&args.organization, executor)
        .await
        .wrap_err("resolving the standalone shell's Azure DevOps identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsBuildListArgs);

cloud_terrastodon_registry::register_operation!(AzureDevOpsBuildListArgs, cli);

cloud_terrastodon_app::register_cli_prepare!(AzureDevOpsBuildListArgs, prepare_build_list);

cloud_terrastodon_app::register_cli_text_formatter!(
    AzureDevOpsBuildListArgs,
    Vec<Arc<AzureDevOpsBuild>>,
    write_builds
);

#[allow(clippy::ptr_arg)]
fn write_builds(
    builds: &Vec<Arc<AzureDevOpsBuild>>,
    writer: &mut dyn Write,
    cancellation: &CancellationScope,
) -> Result<()> {
    if builds.is_empty() {
        writeln!(writer, "No builds found.")?;
        return Ok(());
    }
    writeln!(
        writer,
        "{} ({})",
        "Builds".if_supports_color(Stream::Stdout, |text| text
            .style(Style::new().cyan().bold())),
        builds.len()
    )?;
    for build in builds {
        cancellation.bail_if_cancelled()?;
        let definition = format!(
            "{} ({})",
            output::terminal_text(
                build
                    .definition
                    .name
                    .as_ref()
                    .map(|name| name.as_str())
                    .unwrap_or("(name unavailable)"),
            )
            .if_supports_color(Stream::Stdout, |text| text.bold()),
            build
                .definition
                .id
                .if_supports_color(Stream::Stdout, |id| id.green())
        );
        let status = output::terminal_text(build.status.as_str());
        let status_style = match status.to_ascii_lowercase().as_str() {
            "succeeded" | "deleted" => Style::new().green(),
            "failed" => Style::new().red(),
            "partiallysucceeded" | "inprogress" | "cancelling" | "notstarted" | "would delete"
            | "skipped" => Style::new().yellow(),
            _ => Style::new().dimmed(),
        };
        let result =
            output::terminal_text(build.result.as_ref().map_or("—", |result| result.as_str()));
        let result_style = match result.to_ascii_lowercase().as_str() {
            "succeeded" | "deleted" => Style::new().green(),
            "failed" => Style::new().red(),
            "partiallysucceeded" | "inprogress" | "cancelling" | "notstarted" | "would delete"
            | "skipped" => Style::new().yellow(),
            _ => Style::new().dimmed(),
        };
        writeln!(
            writer,
            "  {}  {}  {}  {} / {}  {}",
            build.id.if_supports_color(Stream::Stdout, |id| id.green()),
            output::terminal_text(build.build_number.as_str())
                .if_supports_color(Stream::Stdout, |text| text.bold()),
            definition,
            status.if_supports_color(Stream::Stdout, |text| text.style(status_style)),
            result.if_supports_color(Stream::Stdout, |text| text.style(result_style)),
            output::terminal_text(&build.source_branch)
                .if_supports_color(Stream::Stdout, |text| text.dimmed())
        )?;
    }
    Ok(())
}
