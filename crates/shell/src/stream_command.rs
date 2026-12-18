use crate::AgentShellCommand;
use crate::job_query::JobQuery;
use crate::stream_list_command::StreamListCommand;
use crate::stream_pause_cli::StreamPauseArgs;
use crate::stream_resume_cli::StreamResumeArgs;
use crate::stream_show_command::StreamShowCommand;
use eyre::Result;
use facet::Facet;

/// List or inspect streams in this shell session.
#[derive(Clone, Facet)]
pub struct StreamCommand {
    #[facet(figue::subcommand)]
    pub command: StreamSubcommand,
}

#[derive(Clone, Facet)]
#[repr(u8)]
pub enum StreamSubcommand {
    /// Enumerate live and retained streams in this session.
    List(StreamListCommand),
    /// Show one stream by ID.
    Show(StreamShowCommand),
    Resume(StreamResumeArgs),
    Pause(StreamPauseArgs),
}

impl StreamCommand {
    pub(crate) fn prepare(&self) -> Result<(&'static AgentShellCommand, String, bool)> {
        let command = match &self.command {
            StreamSubcommand::List(args) => AgentShellCommand::for_args(args)?,
            StreamSubcommand::Pause(args) => AgentShellCommand::for_args(args)?,
            StreamSubcommand::Resume(args) => AgentShellCommand::for_args(args)?,
            StreamSubcommand::Show(args) => AgentShellCommand::for_args(args)?,
        };
        Ok((command, command.name.clone(), false))
    }

    pub(crate) fn query(&self) -> JobQuery<'_> {
        match &self.command {
            StreamSubcommand::List(_) => JobQuery::List,
            StreamSubcommand::Pause(args) => JobQuery::Pause { id: &args.id },
            StreamSubcommand::Resume(args) => JobQuery::Resume { id: &args.id },
            StreamSubcommand::Show(args) => JobQuery::Stream { id: &args.id },
        }
    }
}
