use super::*;
use crate::AgentApprovalStore;
use crate::AgentChatThreadId;
use crate::AgentShellCommand;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::ExecutionOrigin;
use cloud_terrastodon_ollama_types::OllamaMessage;
use cloud_terrastodon_ollama_types::OllamaMessageRole;
use eyre::Result;
use facet::Facet;
#[derive(Debug, Facet)]
pub struct AgentChatArgs {
    #[facet(figue::subcommand)]
    pub command: AgentChatCommand,
}
#[derive(Debug, Facet)]
#[repr(u8)]
pub enum AgentChatCommand {
    /// Rename a chat.
    Rename(AgentChatRenameArgs),
    /// Select a model for future turns.
    Model(AgentChatModelArgs),
    /// Select the rule profile for subsequent tool calls in this conversation.
    Permissions(AgentChatPermissionsArgs),
    /// Create an idle chat in the current profile.
    Create(AgentChatCreateArgs),
    /// Permanently delete a reviewed chat and its history.
    Delete(AgentChatDeleteArgs),
    /// List durable chats in this profile.
    List(AgentChatListArgs),
    /// Show the current chat state without advancing it.
    Status(AgentChatStatusArgs),
    /// Inspect the current chat or replay a particular revision.
    Show(AgentChatShowArgs),
    /// Return the versioned audit history including model requests.
    Export(AgentChatExportArgs),
    /// Copy the working context or last recorded request at a revision.
    Transcript(AgentChatTranscriptArgs),
    /// Persist a message for the next turn or steer the active turn.
    Send(AgentChatSendArgs),
    /// Suspend new work without cancelling active work.
    Pause(AgentChatPauseArgs),
    /// Allow work on a paused chat.
    Resume(AgentChatResumeArgs),
    /// Get the chat bound to this shell execution.
    Current(AgentChatCurrentArgs),
    /// Block until one transition finishes or input is required.
    Step(AgentChatStepArgs),
    /// Pump the chat to idle, yielding on approval by default.
    Wait(AgentChatWaitArgs),
    /// Cancel the active turn.
    Cancel(AgentChatCancelArgs),
    /// Skip all outstanding proposals and request another inference.
    Supersede(AgentChatSupersedeArgs),
    /// Assign or release a notebook driver.
    Driver(AgentChatDriverArgs),
    /// Observe chat transitions.
    Event(AgentChatEventArgs),
    /// Manage chat limits records.
    Limits(AgentChatLimitsArgs),
    /// Manage chat tool records.
    Tool(AgentChatToolArgs),
    /// Manage chat context records.
    Context(AgentChatContextArgs),
    /// Manage chat fork records.
    Fork(AgentChatForkArgs),
    /// Manage chat draft records.
    Draft(AgentChatDraftArgs),
    /// Manage chat message records.
    Message(AgentChatMessageArgs),
}
impl AgentChatArgs {
    pub(crate) fn prepare(&self) -> Result<&'static AgentShellCommand> {
        match &self.command {
            AgentChatCommand::Rename(a) => AgentShellCommand::for_args(a),
            AgentChatCommand::Model(a) => AgentShellCommand::for_args(a),
            AgentChatCommand::Permissions(a) => AgentShellCommand::for_args(a),
            AgentChatCommand::Create(a) => AgentShellCommand::for_args(a),
            AgentChatCommand::Delete(a) => AgentShellCommand::for_args(a),
            AgentChatCommand::List(a) => AgentShellCommand::for_args(a),
            AgentChatCommand::Status(a) => AgentShellCommand::for_args(a),
            AgentChatCommand::Show(a) => AgentShellCommand::for_args(a),
            AgentChatCommand::Export(a) => AgentShellCommand::for_args(a),
            AgentChatCommand::Transcript(a) => AgentShellCommand::for_args(a),
            AgentChatCommand::Send(a) => AgentShellCommand::for_args(a),
            AgentChatCommand::Pause(a) => AgentShellCommand::for_args(a),
            AgentChatCommand::Resume(a) => AgentShellCommand::for_args(a),
            AgentChatCommand::Current(a) => AgentShellCommand::for_args(a),
            AgentChatCommand::Step(a) => AgentShellCommand::for_args(a),
            AgentChatCommand::Wait(a) => AgentShellCommand::for_args(a),
            AgentChatCommand::Cancel(a) => AgentShellCommand::for_args(a),
            AgentChatCommand::Supersede(a) => AgentShellCommand::for_args(a),
            AgentChatCommand::Driver(a) => a.prepare(),
            AgentChatCommand::Event(a) => a.prepare(),
            AgentChatCommand::Limits(a) => a.prepare(),
            AgentChatCommand::Tool(a) => a.prepare(),
            AgentChatCommand::Context(a) => a.prepare(),
            AgentChatCommand::Fork(a) => a.prepare(),
            AgentChatCommand::Draft(a) => a.prepare(),
            AgentChatCommand::Message(a) => a.prepare(),
        }
    }
    pub(crate) fn shape(&self) -> &'static facet::Shape {
        match &self.command {
            AgentChatCommand::Rename(_) => <ChatStatus as Facet>::SHAPE,
            AgentChatCommand::Model(_) => <ChatStatus as Facet>::SHAPE,
            AgentChatCommand::Permissions(_) => <ChatStatus as Facet>::SHAPE,
            AgentChatCommand::Create(_a) => <ChatStatus as Facet>::SHAPE,
            AgentChatCommand::Delete(_) => AgentChatThreadId::SHAPE,
            AgentChatCommand::List(_a) => <Vec<ChatStatus> as Facet>::SHAPE,
            AgentChatCommand::Status(_a) => <ChatDriverStatus as Facet>::SHAPE,
            AgentChatCommand::Show(_a) => <ChatSnapshot as Facet>::SHAPE,
            AgentChatCommand::Export(_a) => <Vec<ChatEvent> as Facet>::SHAPE,
            AgentChatCommand::Transcript(_) => <String as Facet>::SHAPE,
            AgentChatCommand::Send(_a) => <ChatMessageId as Facet>::SHAPE,
            AgentChatCommand::Pause(_a) => <ChatStatus as Facet>::SHAPE,
            AgentChatCommand::Resume(_a) => <ChatStatus as Facet>::SHAPE,
            AgentChatCommand::Current(_a) => AgentChatThreadId::SHAPE,
            AgentChatCommand::Step(_a) => <ChatStatus as Facet>::SHAPE,
            AgentChatCommand::Wait(_a) => <ChatStatus as Facet>::SHAPE,
            AgentChatCommand::Cancel(_a) => <ChatStatus as Facet>::SHAPE,
            AgentChatCommand::Supersede(_a) => <ChatStatus as Facet>::SHAPE,
            AgentChatCommand::Driver(a) => a.shape(),
            AgentChatCommand::Event(a) => a.shape(),
            AgentChatCommand::Limits(_a) => _a.shape(),
            AgentChatCommand::Tool(_a) => _a.shape(),
            AgentChatCommand::Context(_a) => _a.shape(),
            AgentChatCommand::Fork(_a) => _a.shape(),
            AgentChatCommand::Draft(_a) => _a.shape(),
            AgentChatCommand::Message(_a) => _a.shape(),
        }
    }
    pub(crate) async fn invoke(
        self,
        rules: &AgentApprovalStore,
        origin: ExecutionOrigin,
        executor: Option<&cloud_terrastodon_execution::CloudTerrastodonExecutor>,
        variables: Option<&crate::ShellVariables>,
    ) -> Result<CliOutput> {
        super::chat_event::CALLER
            .scope(
                executor.map(|e| e.scope_context().clone()),
                Box::pin(self.invoke_scoped(rules, origin, executor, variables)),
            )
            .await
    }
    async fn invoke_scoped(
        self,
        rules: &AgentApprovalStore,
        origin: ExecutionOrigin,
        executor: Option<&cloud_terrastodon_execution::CloudTerrastodonExecutor>,
        variables: Option<&crate::ShellVariables>,
    ) -> Result<CliOutput> {
        if origin == ExecutionOrigin::Agent {
            use crate::ShellRuleEngine;
            use cloud_terrastodon_app::RegisteredCliLeaf;
            use facet_reflect::Peek;
            let leaf = RegisteredCliLeaf::selected_value(Peek::new(&self))?
                .ok_or_else(|| eyre::eyre!("Missing chat operation"))?;
            let stage =
                self.prepare()?
                    .stage(String::new(), Default::default(), Some(leaf), None, None);
            let request = match executor {
                Some(exec) => stage.decision_for_executor(exec),
                None => stage.to_decision_request(origin, Default::default()),
            };
            ShellRuleEngine::check_chat_scope(
                &request,
                Some(rules),
                variables.map(|workspace| &workspace.rule_profile),
            )?;
        }
        let store = rules.chats();
        match self.command {
            AgentChatCommand::Rename(a) => Ok(CliOutput::facet(
                store
                    .append(a.chat_id, None, origin, ChatChange::Renamed(a.title))?
                    .status,
            )),
            AgentChatCommand::Model(a) => Ok(CliOutput::facet(
                store
                    .append(a.chat_id, None, origin, { ChatChange::Model(a.model) })?
                    .status,
            )),
            AgentChatCommand::Permissions(a) => {
                rules.load()?.profile(&a.profile)?;
                Ok(CliOutput::facet(
                    store
                        .append(
                            a.chat_id,
                            None,
                            origin,
                            ChatChange::Permissions { profile: a.profile },
                        )?
                        .status,
                ))
            }
            AgentChatCommand::Create(a) => {
                let profile = a.profile.unwrap_or_default();
                if !profile.follows_active() {
                    eyre::ensure!(
                        origin == ExecutionOrigin::User,
                        "Only a user can select a chat profile"
                    );
                    rules.load()?.profile(&profile)?;
                }
                Ok(CliOutput::facet(
                    store.create_with_profile(
                        a.model,
                        a.title
                            .map(|t| t.to_string())
                            .unwrap_or_else(|| "New chat".into()),
                        rules.prompt_store().load()?,
                        origin,
                        profile,
                    )?,
                ))
            }
            AgentChatCommand::List(_) => Ok(CliOutput::facet(store.list()?)),
            AgentChatCommand::Delete(a) => a.invoke(
                &store,
                executor
                    .ok_or_else(|| eyre::eyre!("Executor required for deletion"))?
                    .cancellation(),
            ),
            AgentChatCommand::Transcript(a) => a.invoke(
                &store,
                origin,
                executor
                    .ok_or_else(|| eyre::eyre!("Executor required"))?
                    .cancellation(),
            ),
            AgentChatCommand::Status(a) => Ok(CliOutput::facet(store.driver_status(a.chat_id)?)),
            AgentChatCommand::Show(a) => Ok(CliOutput::facet(
                store.at(a.chat_id, a.revision)?.visible_to(origin),
            )),
            AgentChatCommand::Export(a) => Ok(CliOutput::facet(
                store
                    .history(a.chat_id)?
                    .into_iter()
                    .map(|e| e.visible_to(origin))
                    .collect::<Vec<_>>(),
            )),
            AgentChatCommand::Send(a) => Ok(CliOutput::facet({
                eyre::ensure!(!(a.steer && a.queue), "Choose either --steer or --queue");
                let message = ChatMessage::new(
                    origin,
                    OllamaMessage::new(
                        {
                            let role = a.role.unwrap_or(OllamaMessageRole::User);
                            eyre::ensure!(
                                !matches!(role, OllamaMessageRole::Tool),
                                "Tool messages require matching calls. Use a context draft."
                            );
                            role
                        },
                        a.text,
                    ),
                );
                let id = message.id;
                let delivery = if a.steer {
                    ChatDelivery::Steer
                } else {
                    ChatDelivery::Queue
                };
                store.append(
                    a.chat_id,
                    None,
                    origin,
                    ChatChange::Enqueued(QueuedMessage { message, delivery }),
                )?;
                id
            })),
            AgentChatCommand::Pause(a) => Ok(CliOutput::facet(
                store
                    .append(a.chat_id, None, origin, ChatChange::Paused)?
                    .status,
            )),
            AgentChatCommand::Resume(a) => Ok(CliOutput::facet(
                store
                    .append(a.chat_id, None, origin, ChatChange::Resumed)?
                    .status,
            )),
            AgentChatCommand::Current(_) => Ok(CliOutput::facet(
                executor
                    .ok_or_else(|| eyre::eyre!("No bound chat"))?
                    .scope_context()
                    .thread_id
                    .as_deref()
                    .ok_or_else(|| eyre::eyre!("No bound chat"))?
                    .parse::<AgentChatThreadId>()?,
            )),
            AgentChatCommand::Step(a) => Ok(CliOutput::facet(
                store
                    .drive(
                        a.chat_id,
                        rules,
                        executor.ok_or_else(|| eyre::eyre!("Executor required"))?,
                        &store.session(a.chat_id)?,
                        ChatDriveMode::Step,
                    )
                    .await?,
            )),
            AgentChatCommand::Wait(a) => {
                let executor = executor.ok_or_else(|| eyre::eyre!("Executor required"))?;
                let session = store.session(a.chat_id)?;
                let status = store
                    .drive(
                        a.chat_id,
                        rules,
                        executor,
                        &session,
                        ChatDriveMode::Wait {
                            follow: a.follow,
                            yield_on_approval: a.yield_on_approval,
                        },
                    )
                    .await?;
                Ok(CliOutput::facet(status))
            }
            AgentChatCommand::Cancel(a) => Ok(CliOutput::facet(
                store
                    .append(
                        a.chat_id,
                        None,
                        origin,
                        ChatChange::Progress(ChatProgress::Cancelled),
                    )?
                    .status,
            )),
            AgentChatCommand::Supersede(a) => Ok(CliOutput::facet({
                let mut chat = store.snapshot(a.chat_id)?;
                store
                    .append(
                        a.chat_id,
                        Some(chat.status.revision),
                        origin,
                        ChatChange::Progress(chat.supersede()?),
                    )?
                    .status
            })),
            AgentChatCommand::Driver(a) => a.invoke(rules, origin).await,
            AgentChatCommand::Event(a) => a.invoke(rules, executor, origin).await,
            AgentChatCommand::Limits(a) => a.invoke(rules, executor, origin).await,
            AgentChatCommand::Tool(a) => a.invoke(rules, origin),
            AgentChatCommand::Context(a) => Box::pin(a.invoke(rules, origin, executor)).await,
            AgentChatCommand::Fork(a) => {
                Box::pin(a.invoke(rules, origin, executor, variables)).await
            }
            AgentChatCommand::Draft(a) => Box::pin(a.invoke(rules, origin, executor)).await,
            AgentChatCommand::Message(a) => a.invoke(rules, origin),
        }
    }
}
