use super::AzureDevOpsBuildLogArgs;
use super::AzureDevOpsBuildShowArgs;
use super::AzureDevOpsBuildTimelineArgs;
use super::definition::AzureDevOpsBuildDefinitionArgs;
use super::list::AzureDevOpsBuildListArgs;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use facet::Facet;

/// Build runs, pipeline definitions, and definition folders.
#[derive(Debug, Clone, Facet)]
pub struct AzureDevOpsBuildArgs {
    #[facet(figue::subcommand)]
    pub command: AzureDevOpsBuildCommand,
}

impl AzureDevOpsBuildArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        self.command.invoke(executor).await
    }
}

/// Commands for build runs, pipeline definitions, and definition folders.
#[derive(Debug, Clone, Facet)]
#[repr(u8)]
pub enum AzureDevOpsBuildCommand {
    /// List recent build runs in a project.
    List(AzureDevOpsBuildListArgs),
    /// Show metadata for a pipeline run.
    Show(AzureDevOpsBuildShowArgs),
    /// Show stages, jobs, and tasks in a pipeline run.
    Timeline(AzureDevOpsBuildTimelineArgs),
    /// Read an individual log from a pipeline run.
    Log(AzureDevOpsBuildLogArgs),
    /// List pipeline definitions and manage their folders.
    Definition(AzureDevOpsBuildDefinitionArgs),
}

impl AzureDevOpsBuildCommand {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        match self {
            Self::List(args) => Box::pin(args.invoke(executor)).await,
            Self::Show(args) => Box::pin(args.invoke(executor)).await,
            Self::Timeline(args) => Box::pin(args.invoke(executor)).await,
            Self::Log(args) => Box::pin(args.invoke(executor)).await,
            Self::Definition(args) => Box::pin(args.invoke(executor)).await,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pipeline_timeline_command_parses_explicit_timeline_id() {
        let timeline = "ed3f9be6-85f7-42ba-bec2-731f6108927c";
        let parsed = figue::from_slice::<AzureDevOpsBuildArgs>(&[
            "timeline",
            "42",
            "--org",
            "synthetic",
            "--project",
            "Synthetic pipeline",
            "--timeline-id",
            timeline,
        ])
        .into_result()
        .unwrap()
        .get();
        let AzureDevOpsBuildCommand::Timeline(args) = parsed.command else {
            panic!("expected a timeline command");
        };
        assert_eq!(args.id.get(), 42);
        assert_eq!(args.timeline_id.unwrap().to_string(), timeline);
    }

    #[test]
    fn pipeline_log_command_requires_scope_and_parses_typed_ids() {
        let parsed = figue::from_slice::<AzureDevOpsBuildArgs>(&[
            "log",
            "42",
            "--log-id",
            "7",
            "--org",
            "synthetic",
            "--project",
            "Synthetic pipeline",
            "--no-cache",
        ])
        .into_result()
        .unwrap()
        .get();
        let AzureDevOpsBuildCommand::Log(args) = parsed.command else {
            panic!("expected a log command");
        };
        assert_eq!(args.id.get(), 42);
        assert_eq!(args.log_id.to_string(), "7");
        assert!(args.no_cache);
        assert_eq!(args.organization.name(), "synthetic");
        assert_eq!(args.project.to_string(), "Synthetic pipeline");

        assert!(
            figue::from_slice::<AzureDevOpsBuildArgs>(&[
                "log",
                "42",
                "--log-id",
                "7",
                "--org",
                "synthetic"
            ])
            .into_result()
            .is_err()
        );
    }
}
