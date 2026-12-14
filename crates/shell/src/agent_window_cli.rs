use crate::AgentShellCommand;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::ExecutionOrigin;
use eyre::Result;
use eyre::ensure;
use facet::Facet;

#[derive(Debug, Facet)]
pub struct AgentWindowArgs {
    #[facet(figue::subcommand)]
    pub command: AgentWindowCommand,
}

#[derive(Debug, Facet)]
#[repr(u8)]
pub enum AgentWindowCommand {
    /// List process IDs of reachable windows.
    List(crate::AgentWindowListArgs),
    /// Open resource-groups, subscriptions, resources, home, mods, notebooks, agent-chat or chat/ID. Defaults to a new tab.
    Navigate(crate::AgentWindowNavigateArgs),
    /// Move the window to screen coordinates in logical points.
    Move(crate::AgentWindowMoveArgs),
    /// Save a new PNG. Optional region is x,y,width,height in physical client pixels.
    Capture(crate::AgentWindowCaptureArgs),
    /// List open chat IDs and titles.
    Chats(crate::AgentWindowChatsArgs),
    /// Export a chat transcript. Use --context for the model payload and --copy for the clipboard.
    History(crate::AgentWindowHistoryArgs),
}

impl AgentWindowArgs {
    pub(crate) fn prepare(&self) -> Result<&'static AgentShellCommand> {
        match &self.command {
            AgentWindowCommand::List(args) => AgentShellCommand::for_args(args),
            AgentWindowCommand::Navigate(args) => AgentShellCommand::for_args(args),
            AgentWindowCommand::Move(args) => AgentShellCommand::for_args(args),
            AgentWindowCommand::Capture(args) => AgentShellCommand::for_args(args),
            AgentWindowCommand::Chats(args) => AgentShellCommand::for_args(args),
            AgentWindowCommand::History(args) => AgentShellCommand::for_args(args),
        }
    }

    pub(crate) async fn invoke(self, origin: ExecutionOrigin) -> Result<CliOutput> {
        use crate::WindowAction;
        use crate::agent_window::request;
        ensure!(
            origin == ExecutionOrigin::User
                || matches!(self.command, AgentWindowCommand::Navigate(_)),
            "Only the user can inspect or move an open window"
        );
        let output = match self.command {
            AgentWindowCommand::List(_) => request(None, WindowAction::Ping, None).await?,
            AgentWindowCommand::Navigate(args) => {
                let pid = if origin == ExecutionOrigin::Agent {
                    ensure!(
                        args.pid.is_none() && !args.page.starts_with("chat/"),
                        "An agent can only navigate local pages"
                    );
                    Some(std::process::id())
                } else {
                    args.pid
                };
                request(
                    pid,
                    WindowAction::Navigate {
                        page: args.page,
                        current: args.current,
                    },
                    None,
                )
                .await?
            }
            AgentWindowCommand::Move(args) => {
                request(
                    args.pid,
                    WindowAction::Move {
                        x: args.x,
                        y: args.y,
                    },
                    None,
                )
                .await?
            }
            AgentWindowCommand::Chats(args) => request(args.pid, WindowAction::Chats, None).await?,
            AgentWindowCommand::History(args) => {
                request(
                    args.pid,
                    WindowAction::History {
                        id: args.id.to_string(),
                        context: args.context,
                        copy: args.copy,
                    },
                    None,
                )
                .await?
            }
            AgentWindowCommand::Capture(args) => {
                let region = args
                    .region
                    .as_deref()
                    .map(crate::agent_window::region)
                    .transpose()?;
                request(args.pid, WindowAction::Capture { region }, Some(args.path)).await?
            }
        };
        Ok(crate::AgentPromptShowArgs::output(output))
    }
}
