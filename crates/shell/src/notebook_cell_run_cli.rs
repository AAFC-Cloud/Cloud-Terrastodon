use crate::AgentApprovalStore;
use crate::CloudTerrastodonShellExpression;
use crate::NotebookCellExecutionSummary;
use crate::NotebookCellKind;
use crate::NotebookCellResult;
use crate::NotebookEventKind;
use crate::NotebookId;
use crate::NotebookShowArgs;
use crate::NotebookStore;
use crate::ShellCommandContextRequirement;
use crate::ShellContextKind;
use crate::ShellVariables;
use crate::shell_scope_guard::ShellScopeGuard;
use crate::shell_variable_access::ShellVariableAccess;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_app::OutputFormat;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::ExecutionOrigin;
use cloud_terrastodon_execution::ExpressionSurface;
use eyre::ensure;
use facet::Facet;
use jiff::Timestamp;
use tracing::warn;

/// Execute a curated Notebook code cell under the caller's own principal and
/// authorization policy, appending a lightweight execution summary event.
#[derive(Debug, Default, Clone, Facet)]
pub struct NotebookCellRunArgs {
    /// 0-based cell ordinal, cell name, or cell UUID.
    #[facet(figue::positional)]
    pub selector: String,
    /// Target Notebook ID; defaults to the active Notebook when omitted.
    #[facet(figue::named, default)]
    pub notebook: Option<NotebookId>,
}

impl NotebookCellRunArgs {
    pub(crate) fn invoke<'a>(
        self,
        store: &'a NotebookStore,
        executor: &'a CloudTerrastodonExecutor,
        rule_store: &'a AgentApprovalStore,
        workspace: ShellVariableAccess<'a>,
    ) -> ExecutionFuture<'a, CliOutput> {
        Box::pin(async move {
            let id = NotebookShowArgs::resolve_notebook_id(self.notebook, executor)?;
            let snapshot = store.snapshot(id, None)?;
            let (_, cell) = snapshot.resolve_cell(&self.selector)?;
            ensure!(
                executor.origin() != ExecutionOrigin::Agent || cell.disclosure.allows_agent_read(),
                "cell {} is Private (human-only) and cannot be run by an agent",
                self.selector
            );
            ensure!(
                cell.kind == NotebookCellKind::Code,
                "cell {} is Markdown and cannot be executed",
                self.selector
            );
            let cell_id = cell.id;
            let source = cell.source.clone();
            let produces = cell.produces_variables.clone();
            let consumes = cell.consumes_variables.clone();

            let cell_executor = executor.with_scope_context(
                executor
                    .scope_context()
                    .clone()
                    .with_surface(ExpressionSurface::NotebookCell)
                    .with_notebook_id(id.to_string())
                    .with_cell_id(cell_id.to_string())
                    .with_new_cell_run(cloud_terrastodon_ctmp::digest(source.as_bytes())),
            );

            let profile = match executor.origin() {
                ExecutionOrigin::User => snapshot.human_profile_id.clone(),
                ExecutionOrigin::Agent => snapshot.agent_profile_id.clone(),
            };
            // A read-only invocation cannot change the caller's session. Give
            // it a view with the target notebook's selected profile instead.
            let mut local;
            let workspace = match workspace {
                ShellVariableAccess::Writable(vars) => ShellVariableAccess::Writable(vars),
                access => {
                    local = access
                        .read()
                        .cloned()
                        .unwrap_or_else(ShellVariables::default);
                    local.rule_profile = profile.clone();
                    ShellVariableAccess::ReadOnly(&local)
                }
            };
            let mut nested = ShellScopeGuard::new(workspace).with_profile(profile);
            let run_result = async {
                let expression: CloudTerrastodonShellExpression = source.parse()?;
                let prepared = expression
                    .prepare_notebook_with_variables_in(
                        &cell_executor,
                        nested.access.read(),
                        false,
                        rule_store,
                    )
                    .await?;
                prepared
                    .invoke_in(
                        &cell_executor,
                        rule_store,
                        nested.access.reborrow(),
                        None,
                        None,
                    )
                    .await
            }
            .await;

            match run_result {
                Ok(output) => {
                    let preview = if output.provenance().has_hidden_content() {
                        None
                    } else {
                        match output.render(
                            Some(OutputFormat::Text),
                            false,
                            cell_executor.cancellation(),
                        ) {
                            Ok(text) => text
                                .map(|text| NotebookCellExecutionSummary::bounded_preview(&text)),
                            Err(error) => {
                                warn!(%id, %cell_id, error = %error, "Failed to render notebook execution preview");
                                None
                            }
                        }
                    };
                    let output_shape = output.peek_facet().map(|peek| peek.shape().to_string());
                    let summary = NotebookCellExecutionSummary {
                        executed_at: Timestamp::now(),
                        actor: cell_executor.origin(),
                        command: source,
                        succeeded: !output.is_failure(),
                        output_shape,
                        row_count: None,
                        preview,
                        error_summary: None,
                        assigned_variables: produces,
                        referenced_variables: consumes,
                    };
                    let event = store.append_event(
                        id,
                        cell_executor.origin(),
                        NotebookEventKind::CellExecuted { cell_id, summary },
                    )?;
                    if let Some(variables) = nested.access.read() {
                        let result = match output.failure() {
                            Some(error) => {
                                NotebookCellResult::failure(error, output.provenance().clone())
                            }
                            None => NotebookCellResult::Success(output.clone_receipt()),
                        };
                        variables.notebook_outputs.record(
                            id,
                            cell_id,
                            Some(event.revision),
                            &cell.source,
                            result,
                        );
                    }
                    Ok(output)
                }
                Err(error) => {
                    if let Some(variables) = nested.access.read() {
                        variables.notebook_outputs.record(
                            id,
                            cell_id,
                            None,
                            &source,
                            NotebookCellResult::failure(
                                &error,
                                NotebookCellResult::failure_provenance(&source, &error, variables),
                            ),
                        );
                    }
                    let summary = NotebookCellExecutionSummary {
                        executed_at: Timestamp::now(),
                        actor: cell_executor.origin(),
                        command: source,
                        succeeded: false,
                        output_shape: None,
                        row_count: None,
                        preview: None,
                        // An error has no output provenance. Return the full report
                        // to the caller, but never persist potentially hidden inputs.
                        error_summary: Some("Cell execution failed".to_owned()),
                        assigned_variables: produces,
                        referenced_variables: consumes,
                    };
                    if let Err(append_error) = store.append_event(
                        id,
                        cell_executor.origin(),
                        NotebookEventKind::CellExecuted { cell_id, summary },
                    ) {
                        warn!(%id, %cell_id, error = %append_error, "Failed to record notebook execution failure");
                    }
                    Err(error)
                }
            }
        })
    }
}

cloud_terrastodon_registry::register_thing!(NotebookCellRunArgs);
cloud_terrastodon_registry::register_agent_command!(
    NotebookCellRunArgs,
    ask_by_default: true,
    effects = [Write],
);
crate::register_shell_command_context!(
    NotebookCellRunArgs,
    ShellCommandContextRequirement::new::<NotebookCellRunArgs>().with_required_contexts(&[
        ShellContextKind::ShellWorkspace,
        ShellContextKind::AgentChatThread,
    ]),
);

#[tokio::test]
async fn nested_notebook_tests_use_the_saved_selection_and_restore_the_caller() -> eyre::Result<()>
{
    use crate::CommandProfileId;
    use crate::NotebookCellDisclosure;
    use crate::NotebookCellId;
    use crate::RuleTarget;
    use crate::RuleTestResult;
    use cloud_terrastodon_cache::WorkCache;
    use cloud_terrastodon_execution::AnonymousAuthenticationProvider;
    use cloud_terrastodon_execution::ExecutionOrigin::User;
    use std::sync::Arc;
    use teamy_cancellation::CancellationToken;

    let dir = tempfile::tempdir()?;
    let rules = AgentApprovalStore::new(dir.path().into());
    let profile = CommandProfileId::new("private")?;
    rules.create_profile(profile.clone(), None)?;
    let deny = rules.propose_rule(
        &profile,
        None,
        RuleTarget::Both,
        "deny --reason private".parse()?,
        None,
    )?;
    rules.review_profile_rule(&profile, &deny.id, 1, true)?;
    let store = rules.notebook_store();
    let id = NotebookId::new();
    store.create_with_profile(id, "Policy checks", User, profile.clone())?;
    store.append_event(
        id,
        User,
        NotebookEventKind::CellInserted {
            cell_id: NotebookCellId::new(),
            index: 0,
            name: None,
            kind: NotebookCellKind::Code,
            source: "echo private | test --execute deny --disclose deny".into(),
            disclosure: NotebookCellDisclosure::Private,
        },
    )?;
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            );
            let mut session = ShellVariables::default();
            let run = NotebookCellRunArgs {
                notebook: Some(id),
                selector: "0".into(),
            };
            let output = run
                .clone()
                .invoke(
                    &store,
                    &executor,
                    &rules,
                    ShellVariableAccess::Writable(&mut session),
                )
                .await?;
            assert_eq!(
                output.peek_facet().unwrap().get::<Vec<RuleTestResult>>()?[0].profile,
                profile
            );
            assert!(session.rule_profile.follows_active());
            let output = run
                .invoke(
                    &store,
                    &executor,
                    &rules,
                    ShellVariableAccess::ReadOnly(&session),
                )
                .await?;
            assert_eq!(
                output.peek_facet().unwrap().get::<Vec<RuleTestResult>>()?[0].profile,
                profile
            );
            assert!(session.rule_profile.follows_active());
            eyre::Ok(())
        })
        .await
}
