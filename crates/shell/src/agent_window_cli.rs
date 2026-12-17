use crate::AgentShellCommand;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::ExecutionOrigin;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use teamy_cancellation::CancellationScope;

#[derive(Debug, Facet)]
pub struct AgentWindowArgs {
    #[facet(figue::subcommand)]
    pub command: AgentWindowCommand,
}

#[derive(Debug, Facet)]
#[repr(u8)]
pub enum AgentWindowCommand {
    Tab(crate::AgentWindowTabArgs),
    /// List process IDs of reachable windows.
    List(crate::AgentWindowListArgs),
    /// Open resource-groups, subscriptions, resources, home, mods, notebooks, agent-chat, chat/ID or chat/ID/context[/rich|/json]. Defaults to a new tab.
    Navigate(crate::AgentWindowNavigateArgs),
    /// Move the window to screen coordinates in logical points.
    Move(crate::AgentWindowMoveArgs),
    /// Save a new PNG. Optional region is x,y,width,height in physical client pixels.
    Capture(crate::AgentWindowCaptureArgs),
    /// List open chat IDs and titles.
    Chats(crate::AgentWindowChatsArgs),
    /// Export a chat transcript. Use --context for the model payload and --copy for the clipboard.
    History(crate::AgentWindowHistoryArgs),
    /// Wait for window tab changes and return the actual events.
    Event(crate::AgentWindowEventArgs),
}

impl AgentWindowArgs {
    pub(crate) fn prepare(&self) -> Result<&'static AgentShellCommand> {
        match &self.command {
            AgentWindowCommand::Tab(args) => args.prepare(),
            AgentWindowCommand::List(args) => AgentShellCommand::for_args(args),
            AgentWindowCommand::Navigate(args) => AgentShellCommand::for_args(args),
            AgentWindowCommand::Move(args) => AgentShellCommand::for_args(args),
            AgentWindowCommand::Capture(args) => AgentShellCommand::for_args(args),
            AgentWindowCommand::Chats(args) => AgentShellCommand::for_args(args),
            AgentWindowCommand::History(args) => AgentShellCommand::for_args(args),
            AgentWindowCommand::Event(args) => args.prepare(),
        }
    }

    pub(crate) fn static_source_shape(&self) -> &'static facet::Shape {
        match &self.command {
            AgentWindowCommand::Event(args) => args.static_source_shape(),
            _ => String::SHAPE,
        }
    }

    pub(crate) async fn invoke(
        self,
        origin: ExecutionOrigin,
        scope: &CancellationScope,
    ) -> Result<CliOutput> {
        use crate::WindowAction;
        use crate::agent_window::request;
        ensure!(
            origin == ExecutionOrigin::User
                || matches!(
                    self.command,
                    AgentWindowCommand::Navigate(_)
                        | AgentWindowCommand::Tab(_)
                        | AgentWindowCommand::Event(_)
                ),
            "Only the user can inspect or move an open window"
        );
        let output = match self.command {
            AgentWindowCommand::Tab(args) => Box::pin(args.invoke(origin, None)).await?,
            AgentWindowCommand::List(_) => request(None, WindowAction::Ping, None).await?,
            AgentWindowCommand::Navigate(args) => {
                let pid = if origin == ExecutionOrigin::Agent {
                    ensure!(
                        args.pid.is_none()
                            && !args.current
                            && !args.page.starts_with("chat/")
                            && !args.page.starts_with("notebook/"),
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
            AgentWindowCommand::Event(args) => {
                if origin == ExecutionOrigin::Agent {
                    ensure!(
                        matches!(&args.command, crate::agent_window_event_cli::AgentWindowEventCommand::Watch(watch) if watch.window_id == std::process::id()),
                        "An agent can only watch its own window"
                    );
                }
                return args.invoke(scope).await;
            }
        };
        Ok(crate::AgentPromptShowArgs::output(output))
    }
}
#[tokio::test]
async fn agent_navigation_cannot_take_over_tabs() -> Result<()> {
    teamy_cancellation::CancellationToken::new()
        .with_async_scope(async |scope| {
            for (page, current) in [("home", true), ("notebook/id", false), ("chat/id", false)] {
                let args = AgentWindowArgs {
                    command: AgentWindowCommand::Navigate(crate::AgentWindowNavigateArgs {
                        page: page.into(),
                        current,
                        pid: None,
                    }),
                };
                assert!(
                    args.invoke(ExecutionOrigin::Agent, &scope)
                        .await
                        .err()
                        .unwrap()
                        .to_string()
                        .contains("only navigate")
                );
            }
            eyre::Ok(())
        })
        .await
}
