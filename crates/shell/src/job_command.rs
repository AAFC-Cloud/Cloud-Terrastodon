use crate::AgentShellCommand;
use crate::job_list_command::JobListCommand;
use crate::job_query::JobQuery;
use crate::job_show_command::JobShowCommand;
use eyre::Result;
use facet::Facet;

/// List or inspect jobs in this shell session.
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
}

impl JobCommand {
    pub(crate) fn prepare(&self) -> Result<(&'static AgentShellCommand, String, bool)> {
        let command = match &self.command {
            JobSubcommand::List(args) => AgentShellCommand::for_args(args)?,
            JobSubcommand::Show(args) => AgentShellCommand::for_args(args)?,
        };
        Ok((command, command.name.clone(), false))
    }

    pub(crate) fn query(&self) -> JobQuery<'_> {
        match &self.command {
            JobSubcommand::List(_) => JobQuery::List,
            JobSubcommand::Show(args) => JobQuery::Show { id: &args.id },
        }
    }
}
