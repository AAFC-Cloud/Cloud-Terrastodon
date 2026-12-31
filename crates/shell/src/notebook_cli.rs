use crate::AgentApprovalStore;
use crate::AgentShellCommand;
use crate::NotebookCancelArgs;
use crate::NotebookCellArgs;
use crate::NotebookContinueArgs;
use crate::NotebookCreateArgs;
use crate::NotebookDeleteArgs;
use crate::NotebookEventArgs;
use crate::NotebookId;
use crate::NotebookListArgs;
use crate::NotebookPauseArgs;
use crate::NotebookPersistenceArgs;
use crate::NotebookProfileArgs;
use crate::NotebookRunAllArgs;
use crate::NotebookShowArgs;
use crate::NotebookStartArgs;
use crate::NotebookStatusArgs;
use crate::NotebookStopArgs;
use crate::NotebookSummary;
use crate::NotebookViewArgs;
use crate::NotebookWaitArgs;
use crate::ShellVariables;
use crate::shell_pipeline_shape::ShellPipelineShape;
use crate::shell_variable_access::ShellVariableAccess;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use eyre::Result;
use facet::Facet;

/// Inspect and curate event-sourced Cloud Terrastodon Notebooks.
#[derive(Debug, Clone, Facet)]
pub struct NotebookArgs {
    #[facet(figue::subcommand)]
    pub command: NotebookCommand,
}

#[derive(Debug, Clone, Facet)]
#[repr(u8)]
pub enum NotebookCommand {
    /// List persisted Notebooks in the current configuration scope.
    List(NotebookListArgs),
    /// Show a Notebook snapshot at the latest or a historical revision.
    Show(NotebookShowArgs),
    /// Inspect notebook variables, history or permission profiles.
    View(NotebookViewArgs),
    /// Create a new persisted Notebook with an explicit title.
    Create(NotebookCreateArgs),
    /// Permanently delete a reviewed notebook and its history.
    Delete(NotebookDeleteArgs),
    /// Change the rule profile used by this notebook.
    Profile(NotebookProfileArgs),
    /// Inspect, configure or clear local notebook snapshots.
    Persistence(NotebookPersistenceArgs),
    /// Start or attach to the live Notebook host session in a running window.
    Start(NotebookStartArgs),
    /// Show host session state and per-cell run progress.
    Status(NotebookStatusArgs),
    /// Cancel active work and stop the host session.
    Stop(NotebookStopArgs),
    /// Hold new deliveries and launches while running work finishes.
    Pause(NotebookPauseArgs),
    /// Resume a paused host session.
    Continue(NotebookContinueArgs),
    /// Wait for the host to become idle or for a specific run to finish.
    Wait(NotebookWaitArgs),
    /// Cancel the active run or a specific run.
    Cancel(NotebookCancelArgs),
    /// Schedule every eligible code cell in saved order.
    RunAll(NotebookRunAllArgs),
    /// Inspect, add, update, remove, or run Notebook cells.
    Cell(NotebookCellArgs),
    /// Observe Notebook events by revision.
    Event(NotebookEventArgs),
}

impl NotebookArgs {
    /// Entry point for direct terminal CLI invocations (`ct notebook ...`).
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        let rule_store = AgentApprovalStore::for_demo_scope(
            executor.account_scope().map(|scope| scope.account_id()),
        );
        let mut variables = ShellVariables::default();
        variables.standalone = true;
        self.invoke_with_store(
            executor,
            &rule_store,
            ShellVariableAccess::Writable(&mut variables),
        )
        .await
    }

    pub(crate) fn prepare(&self) -> Result<&'static AgentShellCommand> {
        match &self.command {
            NotebookCommand::List(args) => AgentShellCommand::for_args(args),
            NotebookCommand::Show(args) => AgentShellCommand::for_args(args),
            NotebookCommand::Create(args) => AgentShellCommand::for_args(args),
            NotebookCommand::Delete(args) => AgentShellCommand::for_args(args),
            NotebookCommand::View(_) | NotebookCommand::Persistence(_) => {
                eyre::bail!("Manage saved data in the standalone CLI");
            }
            NotebookCommand::Profile(_) => {
                eyre::bail!(
                    "Set the notebook profile on the Permissions page or in the standalone CLI"
                );
            }
            NotebookCommand::Start(args) => AgentShellCommand::for_args(args),
            NotebookCommand::Status(args) => AgentShellCommand::for_args(args),
            NotebookCommand::Stop(args) => AgentShellCommand::for_args(args),
            NotebookCommand::Pause(args) => AgentShellCommand::for_args(args),
            NotebookCommand::Continue(args) => AgentShellCommand::for_args(args),
            NotebookCommand::Wait(args) => AgentShellCommand::for_args(args),
            NotebookCommand::Cancel(args) => AgentShellCommand::for_args(args),
            NotebookCommand::RunAll(args) => AgentShellCommand::for_args(args),
            NotebookCommand::Cell(args) => args.prepare(),
            NotebookCommand::Event(args) => args.prepare(),
        }
    }

    pub(crate) fn static_source_shape(&self) -> Option<ShellPipelineShape> {
        match &self.command {
            NotebookCommand::List(args) => {
                Some(ShellPipelineShape::reflected(args.static_source_shape()))
            }
            NotebookCommand::Show(args) => {
                Some(ShellPipelineShape::reflected(args.static_source_shape()))
            }
            NotebookCommand::View(_) | NotebookCommand::Persistence(_) => None,
            NotebookCommand::Profile(_) => {
                Some(ShellPipelineShape::reflected(NotebookSummary::SHAPE))
            }
            NotebookCommand::Delete(_) => Some(ShellPipelineShape::reflected(NotebookId::SHAPE)),
            NotebookCommand::Create(args) => {
                Some(ShellPipelineShape::reflected(args.static_source_shape()))
            }
            NotebookCommand::Start(args) => {
                Some(ShellPipelineShape::reflected(args.static_source_shape()))
            }
            NotebookCommand::Status(args) => {
                Some(ShellPipelineShape::reflected(args.static_source_shape()))
            }
            NotebookCommand::Stop(args) => {
                Some(ShellPipelineShape::reflected(args.static_source_shape()))
            }
            NotebookCommand::Pause(args) => {
                Some(ShellPipelineShape::reflected(args.static_source_shape()))
            }
            NotebookCommand::Continue(args) => {
                Some(ShellPipelineShape::reflected(args.static_source_shape()))
            }
            NotebookCommand::Wait(args) => {
                Some(ShellPipelineShape::reflected(args.static_source_shape()))
            }
            NotebookCommand::Cancel(args) => {
                Some(ShellPipelineShape::reflected(args.static_source_shape()))
            }
            NotebookCommand::RunAll(args) => {
                Some(ShellPipelineShape::reflected(args.static_source_shape()))
            }
            NotebookCommand::Cell(args) => args.static_source_shape(),
            NotebookCommand::Event(args) => {
                Some(ShellPipelineShape::reflected(args.static_source_shape()))
            }
        }
    }

    pub(crate) fn invoke_with_store<'a>(
        self,
        executor: &'a CloudTerrastodonExecutor,
        rule_store: &'a AgentApprovalStore,
        workspace: ShellVariableAccess<'a>,
    ) -> ExecutionFuture<'a, CliOutput> {
        Box::pin(async move {
            let store = rule_store.notebook_store();
            match self.command {
                NotebookCommand::List(args) => args.invoke(&store, executor.cancellation()),
                NotebookCommand::Show(args) => args.invoke(&store, executor),
                NotebookCommand::Create(args) => args.invoke(&store, rule_store, executor),
                NotebookCommand::Delete(args) => args.invoke(&store, executor.cancellation()),
                NotebookCommand::View(args) => {
                    eyre::ensure!(
                        workspace.read().is_some_and(|vars| vars.standalone),
                        "Use the standalone CLI"
                    );
                    args.invoke(&store, executor)
                }
                NotebookCommand::Persistence(args) => {
                    eyre::ensure!(
                        workspace.read().is_some_and(|vars| vars.standalone),
                        "Use the standalone CLI"
                    );
                    args.invoke(&store, executor)
                }
                NotebookCommand::Profile(args) => args.invoke(&store, rule_store, executor),
                NotebookCommand::Start(args) => args.invoke(executor).await,
                NotebookCommand::Status(args) => args.invoke(executor).await,
                NotebookCommand::Stop(args) => args.invoke(executor).await,
                NotebookCommand::Pause(args) => args.invoke(executor).await,
                NotebookCommand::Continue(args) => args.invoke(executor).await,
                NotebookCommand::Wait(args) => args.invoke(executor).await,
                NotebookCommand::Cancel(args) => args.invoke(executor).await,
                NotebookCommand::RunAll(args) => args.invoke(executor).await,
                NotebookCommand::Cell(args) => {
                    args.invoke(&store, executor, rule_store, workspace).await
                }
                NotebookCommand::Event(args) => args.invoke(&store, executor).await,
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use crate::AgentApprovalStore;
    use crate::CloudTerrastodonShellExpression;
    use crate::NotebookCellDisclosure;
    use crate::NotebookCellId;
    use crate::NotebookCellKind;
    use crate::NotebookCellListArgs;
    use crate::NotebookCellOutputShowArgs;
    use crate::NotebookCellRunArgs;
    use crate::NotebookCellShowView;
    use crate::NotebookCellState;
    use crate::NotebookEvent;
    use crate::NotebookEventKind;
    use crate::NotebookEventWatchArgs;
    use crate::NotebookRevision;
    use crate::NotebookSnapshot;
    use crate::ShellToolResults;
    use crate::ShellVariables;
    use crate::shell_variable_access::ShellVariableAccess;
    use cloud_terrastodon_app::CliOutput;
    use cloud_terrastodon_app::OutputFormat;
    use cloud_terrastodon_cache::WorkCache;
    use cloud_terrastodon_execution::AnonymousAuthenticationProvider;
    use cloud_terrastodon_execution::CloudTerrastodonExecutor;
    use cloud_terrastodon_execution::DisclosurePolicy;
    use cloud_terrastodon_execution::ExecutionOrigin;
    use cloud_terrastodon_execution::OperationAuthorizationScopeContext;
    use eyre::Result;
    use std::sync::Arc;
    use teamy_cancellation::CancellationToken;
    use tempfile::tempdir;

    #[tokio::test]
    async fn notebook_cell_run_and_event_watch_protect_private_and_hidden_values() -> Result<()> {
        let dir = tempdir()?;
        let rules = AgentApprovalStore::new(dir.path().into());
        let store = rules.notebook_store();
        let id = store.create("Privacy", ExecutionOrigin::User)?.id;
        let cell_id = NotebookCellId::new();
        let inserted = store.append_event(
            id,
            ExecutionOrigin::User,
            NotebookEventKind::CellInserted {
                cell_id,
                index: 0,
                kind: NotebookCellKind::Code,
                name: None,
                source: "echo private-initial".into(),
                disclosure: NotebookCellDisclosure::Private,
            },
        )?;
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let user = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope,
                );
                let agent = user.with_origin(ExecutionOrigin::Agent);
                let mut vars = ShellVariables::default();
                let run = NotebookCellRunArgs {
                    selector: "0".into(),
                    notebook: Some(id),
                };
                let denied = run
                    .clone()
                    .invoke(
                        &store,
                        &agent,
                        &rules,
                        ShellVariableAccess::Writable(&mut vars),
                    )
                    .await
                    .expect_err("agent must not run a private cell");
                assert!(format!("{denied:#}").contains("Private (human-only)"));
                assert_eq!(store.snapshot(id, None)?.revision, inserted.revision);
                store.append_event(
                    id,
                    ExecutionOrigin::User,
                    NotebookEventKind::SaveVariable {
                        name: "private-name".into(),
                        enabled: true,
                    },
                )?;
                store.append_event(
                    id,
                    ExecutionOrigin::User,
                    NotebookEventKind::SaveResults {
                        cells: vec![cell_id],
                        enabled: true,
                    },
                )?;
                let mut snapshot = store.snapshot(id, None)?;
                crate::NotebookShowArgs::redact_for_origin(&mut snapshot, ExecutionOrigin::Agent);
                assert!(snapshot.saved_variables.is_empty());
                assert!(!snapshot.cells[0].save_results);

                vars.set(
                    "secret",
                    CliOutput::facet("hidden-payload".to_owned())
                        .with_disclosure(DisclosurePolicy::Hidden),
                )?;
                let update = |source: &str| {
                    store.append_event(
                        id,
                        ExecutionOrigin::User,
                        NotebookEventKind::CellUpdated {
                            cell_id,
                            source: source.to_owned(),
                            name: None,
                        },
                    )
                };
                update("echo private-edited")?;
                run.clone()
                    .invoke(
                        &store,
                        &user,
                        &rules,
                        ShellVariableAccess::Writable(&mut vars),
                    )
                    .await?;
                let restored = store.restore_revision(
                    id,
                    store.snapshot(id, None)?.revision,
                    ExecutionOrigin::User,
                )?;
                let watch = NotebookEventWatchArgs {
                    notebook: id,
                    after: None,
                };
                let private = watch.clone().invoke(&store, &agent).await?;
                let projected = private.peek_facet().unwrap().get::<Vec<NotebookEvent>>()?;
                assert_eq!(projected.len(), 2);
                assert!(matches!(
                    projected[0].kind,
                    NotebookEventKind::Created { .. }
                ));
                assert!(matches!(
                    &projected[1].kind,
                    NotebookEventKind::RevisionRestored {
                        cells, saved_variables, ..
                    } if cells.is_empty() && saved_variables.is_empty()
                ));
                let human = watch.invoke(&store, &user).await?;
                let history = human.peek_facet().unwrap().get::<Vec<NotebookEvent>>()?;
                assert!(history.iter().any(|event| matches!(
                    &event.kind,
                    NotebookEventKind::CellExecuted { summary, .. }
                        if summary.command == "echo private-edited" && summary.preview.is_none()
                )));

                store.append_event(
                    id,
                    ExecutionOrigin::User,
                    NotebookEventKind::CellDisclosureChanged {
                        cell_id,
                        disclosure: NotebookCellDisclosure::SharedWithAgent,
                    },
                )?;
                update("$secret")?;
                let hidden = run
                    .clone()
                    .invoke(
                        &store,
                        &user,
                        &rules,
                        ShellVariableAccess::Writable(&mut vars),
                    )
                    .await?;
                assert!(hidden.provenance().has_hidden_content());
                let show = NotebookCellOutputShowArgs {
                    notebook: Some(id),
                    cell: cell_id,
                    pid: None,
                };
                assert!(
                    show.clone()
                        .invoke(&store, &agent, Some(&vars))
                        .await
                        .is_err()
                );
                assert!(
                    show.clone()
                        .invoke(&store, &user, Some(&vars))
                        .await?
                        .provenance()
                        .has_hidden_content()
                );
                let snapshot = store.snapshot(id, None)?;
                let success = snapshot.cells[0].last_execution.as_ref().unwrap();
                assert!(
                    success.succeeded
                        && success.preview.is_none()
                        && success.error_summary.is_none()
                );

                // A stage can hide its output without a variable binding.
                update("echo invalid | hide | from json")?;
                let failure = run
                    .clone()
                    .invoke(
                        &store,
                        &user,
                        &rules,
                        ShellVariableAccess::Writable(&mut vars),
                    )
                    .await
                    .expect_err("invalid input");
                assert!(format!("{failure:#}").contains("decoding JSON"));
                assert!(
                    show.clone()
                        .invoke(&store, &agent, Some(&vars))
                        .await
                        .is_err()
                );
                assert!(
                    show.clone()
                        .invoke(&store, &user, Some(&vars))
                        .await?
                        .provenance()
                        .has_hidden_content()
                );

                update("$secret | from json")?;
                let error = run
                    .invoke(
                        &store,
                        &user,
                        &rules,
                        ShellVariableAccess::Writable(&mut vars),
                    )
                    .await
                    .expect_err("hidden text is not JSON");
                assert!(format!("{error:#}").contains("decoding JSON"), "{error:#}");
                assert!(
                    show.clone()
                        .invoke(&store, &agent, Some(&vars))
                        .await
                        .is_err()
                );
                assert!(
                    show.clone()
                        .invoke(&store, &user, Some(&vars))
                        .await?
                        .provenance()
                        .has_hidden_content()
                );
                let cmd = show.command();
                let failure = format!("{cmd} | match Err | select report")
                    .parse::<CloudTerrastodonShellExpression>()?
                    .prepare_notebook(&user)
                    .await?
                    .invoke_in(
                        &user,
                        &rules,
                        ShellVariableAccess::ReadOnly(&vars),
                        None,
                        None,
                    )
                    .await?;
                let text = failure
                    .render(Some(OutputFormat::Json), false, user.cancellation())?
                    .unwrap();
                assert!(text.contains("decoding JSON"), "{text}");
                let log = std::fs::read_to_string(store.notebook_path(id))?;
                assert!(!log.contains("hidden-payload"));
                let shared = NotebookEventWatchArgs {
                    notebook: id,
                    after: Some(restored.revision),
                }
                .invoke(&store, &agent)
                .await?;
                let events = shared.peek_facet().unwrap().get::<Vec<NotebookEvent>>()?;
                let NotebookEventKind::CellExecuted { summary, .. } = &events.last().unwrap().kind
                else {
                    eyre::bail!("Missing shared execution failure");
                };
                assert!(!summary.succeeded);
                assert!(summary.preview.is_none());
                assert_eq!(
                    summary.error_summary.as_deref(),
                    Some("Cell execution failed")
                );
                eyre::Ok(())
            })
            .await
    }

    #[tokio::test]
    async fn notebook_shell_commands_curate_address_revisions_and_enforce_private_disclosure()
    -> Result<()> {
        let dir = tempdir()?;
        let rule_store = AgentApprovalStore::new(dir.path().to_path_buf());
        let notebook_store = rule_store.notebook_store();
        let created = notebook_store.create("Ops Investigation", ExecutionOrigin::User)?;

        CancellationToken::new()
            .with_async_scope(async |scope| {
                let user_executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope.clone(),
                )
                .with_origin(ExecutionOrigin::User)
                .with_scope_context(
                    OperationAuthorizationScopeContext::default()
                        .with_notebook_id(created.id.to_string()),
                );
                let agent_log =
                    cloud_terrastodon_execution::OperationAuthorizationDecisionLog::in_memory();
                let agent_executor = user_executor
                    .with_origin(ExecutionOrigin::Agent)
                    .with_authorization_policy(Arc::new(crate::CommandProfilePolicy::for_agent(
                        &crate::CommandProfileId::default(),
                        &rule_store.enable_test_reads()?,
                        agent_log.clone(),
                    )?));

                // Human adds a code cell (defaults to Private) and executes it via `notebook cell run`.
                let mut vars = ShellVariables::default();
                let added = "notebook cell add --name greet \"echo hello-human\""
                    .parse::<CloudTerrastodonShellExpression>()?
                    .prepare_notebook(&user_executor)
                    .await?
                    .invoke_in(
                        &user_executor,
                        &rule_store,
                        crate::shell_variable_access::ShellVariableAccess::Writable(&mut vars),
                        None,
                        None,
                    )
                    .await?;
                let snapshot = added
                    .peek_facet()
                    .expect("add returns snapshot")
                    .get::<NotebookSnapshot>()?;
                assert_eq!(snapshot.revision, NotebookRevision::new(1));
                assert_eq!(snapshot.cells.len(), 1);
                assert_eq!(
                    snapshot.cells[0].disclosure,
                    NotebookCellDisclosure::Private
                );
                let cell_id = snapshot.cells[0].id;

                let list = NotebookCellListArgs::default().invoke(&rule_store.notebook_store(), &user_executor, Some(&vars))?;
                let listed = &list.peek_facet().unwrap().get::<Vec<NotebookCellState>>()?[0];
                assert!(listed.last_execution.is_none());
                assert_eq!(listed.output_type.as_deref(), Some("String"));

                // Human updates cell (advances to revision 2) and runs it (advances to revision 3).
                "notebook cell update greet \"echo secret-output\""
                    .parse::<CloudTerrastodonShellExpression>()?
                    .prepare_notebook(&user_executor)
                    .await?
                    .invoke_in(
                        &user_executor,
                        &rule_store,
                        crate::shell_variable_access::ShellVariableAccess::Writable(&mut vars),
                        None,
                        None,
                    )
                    .await?;
                "notebook cell run 0"
                    .parse::<CloudTerrastodonShellExpression>()?
                    .prepare_notebook(&user_executor)
                    .await?
                    .invoke_in(
                        &user_executor,
                        &rule_store,
                        crate::shell_variable_access::ShellVariableAccess::Writable(&mut vars),
                        None,
                        None,
                    )
                    .await?;

                let command = NotebookCellOutputShowArgs { notebook: Some(created.id), cell: cell_id, pid: None };
                let read = async |suffix: &str| {
                    format!("{} {suffix}", command.command())
                        .parse::<CloudTerrastodonShellExpression>()?
                        .prepare_notebook(&user_executor).await?
                        .invoke_in(&user_executor, &rule_store, ShellVariableAccess::ReadOnly(&vars), None, None).await
                };
                let result = read("").await?;
                assert!(result.peek_facet().unwrap().into_result()?.ok().is_some());
                let value = read("| try").await?;
                assert_eq!(value.peek_facet().unwrap().innermost_peek().as_str(), Some("secret-output"));
                let blocked = command.clone().invoke(&rule_store.notebook_store(), &agent_executor, Some(&vars)).await.unwrap_err();
                assert!(blocked.to_string().contains("Private"));

                // Human can read historical revision 1 and latest revision 3 outputs.
                let r1_view = "notebook cell show 0 --revision 1"
                    .parse::<CloudTerrastodonShellExpression>()?
                    .prepare_notebook(&user_executor)
                    .await?
                    .invoke_in(
                        &user_executor,
                        &rule_store,
                        crate::shell_variable_access::ShellVariableAccess::ReadOnly(&vars),
                        None,
                        None,
                    )
                    .await?;
                let r1 = r1_view
                    .peek_facet()
                    .expect("cell show returns view")
                    .get::<NotebookCellShowView>()?;
                assert_eq!(r1.input.as_deref(), Some("echo hello-human"));
                assert!(r1.output_summary.is_none());

                let r3_view = "notebook cell show greet --output"
                    .parse::<CloudTerrastodonShellExpression>()?
                    .prepare_notebook(&user_executor)
                    .await?
                    .invoke_in(
                        &user_executor,
                        &rule_store,
                        crate::shell_variable_access::ShellVariableAccess::ReadOnly(&vars),
                        None,
                        None,
                    )
                    .await?;
                let r3 = r3_view
                    .peek_facet()
                    .expect("cell show returns view")
                    .get::<NotebookCellShowView>()?;
                assert!(r3.output_summary.as_ref().is_some_and(|s| s.succeeded));

                // Agent CANNOT read a Private human cell's output (`--output` or full show).
                let tool_results = ShellToolResults::default();
                let blocked = "notebook cell show 0 --output"
                    .parse::<CloudTerrastodonShellExpression>()?
                    .prepare_with_tool_results(&agent_executor, &tool_results)
                    .await?
                    .invoke_with_rule_store(&agent_executor, &rule_store)
                    .await
                    .expect_err("agent must be blocked from reading Private cell output");
                assert!(
                    format!("{blocked:#}").contains("Private (human-only)"),
                    "{blocked:#}"
                );

                // `notebook show` redacts Private cell execution summaries for Agent.
                let agent_show = "notebook show"
                    .parse::<CloudTerrastodonShellExpression>()?
                    .prepare_with_tool_results(&agent_executor, &tool_results)
                    .await?
                    .invoke_with_rule_store(&agent_executor, &rule_store)
                    .await?;
                let agent_snap = agent_show
                    .peek_facet()
                    .expect("show returns snapshot")
                    .get::<NotebookSnapshot>()?;
                assert!(agent_snap.cells[0].last_execution.is_none());
                assert!(agent_snap.cells[0].source.is_empty());

                // Once Human toggles disclosure to SharedWithAgent, Agent can read output.
                notebook_store.append_event(
                    created.id,
                    ExecutionOrigin::User,
                    NotebookEventKind::CellDisclosureChanged {
                        cell_id,
                        disclosure: NotebookCellDisclosure::SharedWithAgent,
                    },
                )?;
                let shared_view = "notebook cell show 0 --output"
                    .parse::<CloudTerrastodonShellExpression>()?
                    .prepare_with_tool_results(&agent_executor, &tool_results)
                    .await?
                    .invoke_with_rule_store(&agent_executor, &rule_store)
                    .await?;
                let shared = shared_view
                    .peek_facet()
                    .expect("shared cell show returns view")
                    .get::<NotebookCellShowView>()?;
                assert!(shared.output_summary.as_ref().is_some_and(|s| s.succeeded));
                let shared_result = command.clone().invoke(&notebook_store, &agent_executor, Some(&vars)).await?;
                assert!(shared_result.peek_facet().unwrap().into_result()?.ok().is_some());

                vars.notebook_outputs.set_disclosure(created.id, cell_id, NotebookCellDisclosure::Private);
                assert!(command.clone().invoke(&notebook_store, &agent_executor, Some(&vars)).await.is_err());
                assert!(command.clone().invoke(&notebook_store, &user_executor, Some(&vars)).await.is_ok());

                // Agent can curate and remove cells once granted notebook write permission
                // (appending events without destroying history).
                let remove_stage = "notebook cell remove 0"
                    .parse::<CloudTerrastodonShellExpression>()?
                    .review_stages(None)?
                    .remove(0);
                let remove_req = remove_stage.decision_for_executor(&agent_executor);
                let remove_draft = cloud_terrastodon_execution::PermitResponseDraft {
                    pipeline_match: None,
                    resource_grants: vec![],
                    output_disclosure: Default::default(),
                    grant_timespan: None,
                    execution_timeout: None,
                    max_uses: Some(1),
                    scope: cloud_terrastodon_execution::OperationAuthorizationScope::Notebook {
                        notebook_id: created.id.to_string(),
                        origin: ExecutionOrigin::Agent,
                    },
                    argument_match:
                        cloud_terrastodon_execution::OperationAuthorizationArgumentMatch::AnyArguments,
                    note: Some("Allow notebook cell remove in test".to_owned()),
                };
                agent_log.record_decision(
                    cloud_terrastodon_execution::OperationAuthorizationDecisionResponse::permit(
                        remove_draft.into_permit_details(&remove_req, jiff::Timestamp::now())?,
                    ),
                )?;
                let removed = "notebook cell remove 0"
                    .parse::<CloudTerrastodonShellExpression>()?
                    .prepare_with_tool_results(&agent_executor, &tool_results)
                    .await?
                    .invoke_with_rule_store(&agent_executor, &rule_store)
                    .await?;
                let after_remove = removed
                    .peek_facet()
                    .expect("remove returns snapshot")
                    .get::<NotebookSnapshot>()?;
                assert!(after_remove.cells.is_empty());
                assert!(command.invoke(&notebook_store, &agent_executor, Some(&vars)).await.is_err());
                assert_eq!(after_remove.revision, NotebookRevision::new(5));

                // Historical revision 3 still has the removed cell intact.
                let historical =
                    notebook_store.snapshot(created.id, Some(NotebookRevision::new(3)))?;
                assert_eq!(historical.cells.len(), 1);
                eyre::Ok(())
            })
            .await
    }
}
