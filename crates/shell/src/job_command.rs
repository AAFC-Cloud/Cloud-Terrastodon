use crate::AgentShellCommand;
use crate::job_list_command::JobListCommand;
use crate::job_query::JobQuery;
use crate::job_show_command::JobShowCommand;
use crate::job_watch_command::JobWatchCommand;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use facet::Facet;

/// List, inspect, or follow jobs in this shell session.
#[derive(Clone, Facet)]
pub struct JobCommand {
    #[facet(figue::subcommand)]
    pub command: JobSubcommand,
}

#[derive(Clone, Facet)]
#[repr(u8)]
pub enum JobSubcommand {
    /// Enumerate live and retained jobs in this session.
    List(JobListCommand),
    /// Show one job by ID.
    Show(JobShowCommand),
    /// Follow one job and return its actual changes.
    Watch(JobWatchCommand),
}

impl JobCommand {
    pub(crate) fn prepare(&self) -> Result<(&'static AgentShellCommand, String, bool)> {
        let command = match &self.command {
            JobSubcommand::List(args) => AgentShellCommand::for_args(args)?,
            JobSubcommand::Show(args) => AgentShellCommand::for_args(args)?,
            JobSubcommand::Watch(args) => AgentShellCommand::for_args(args)?,
        };
        Ok((command, command.name.clone(), false))
    }

    pub(crate) fn query(&self) -> JobQuery<'_> {
        match &self.command {
            JobSubcommand::List(_) => JobQuery::List,
            JobSubcommand::Show(args) => JobQuery::Show { id: &args.id },
            JobSubcommand::Watch(_) => JobQuery::Watch,
        }
    }

    pub(crate) async fn invoke(
        self,
        executor: &CloudTerrastodonExecutor,
        variables: Option<&crate::ShellVariables>,
    ) -> Result<CliOutput> {
        match self.command {
            JobSubcommand::Watch(args) => {
                let variables =
                    variables.ok_or_else(|| eyre::eyre!("job watch requires a shell workspace"))?;
                args.invoke(variables, executor).await
            }
            JobSubcommand::List(_) => JobQuery::List.inspect(variables, true),
            JobSubcommand::Show(args) => JobQuery::Show { id: &args.id }.inspect(variables, true),
        }
    }
}
