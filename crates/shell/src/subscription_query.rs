use crate::AgentShellCommand;
use crate::AgentShellStage;
use crate::CloudTerrastodonShellExpression as Expression;
use crate::SubscriptionPreview;
use crate::SubscriptionRelease;
use crate::subscription_filter::SubscriptionFilter;
use crate::subscription_release::RecipientPolicy;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_azure::AzureResourceGroup;
use cloud_terrastodon_azure::SubscriptionId;
use cloud_terrastodon_execution::CloudTerrastodonExecutor as Executor;
use cloud_terrastodon_execution::PipelineInputAuthorization;
use cloud_terrastodon_execution::ValueProvenance;
use cloud_terrastodon_execution::with_page_handler;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;
use std::collections::BTreeSet;
use std::sync::Arc;

/// Opt-in restricted host route. The host supplies its live disclosure policy.
/// The source and trusted transformation are inseparable once compiled.
pub struct SubscriptionQuery {
    source: Expression,
    stages: Vec<AgentShellStage>,
    filter: Option<(SubscriptionFilter, AgentShellStage)>,
    policy: RecipientPolicy,
}

impl SubscriptionQuery {
    pub fn parse(
        text: &str,
        policy: impl Fn(&Executor) -> Result<BTreeSet<SubscriptionId>> + Send + Sync + 'static,
    ) -> Result<Self> {
        let mut source: Expression = text.parse()?;
        ensure!(
            source.following_statements.is_empty(),
            "Expected one restricted inventory pipeline"
        );
        let mut caller = None;
        let mut stages = Vec::new();
        let mut commands = source.commands.iter();
        let head = loop {
            let stage = commands
                .next()
                .ok_or_else(|| eyre!("Missing inventory source"))?
                .review(&mut caller, None)?;
            let switch = stage.is_caller_transition();
            stages.push(stage);
            if !switch {
                break stages
                    .last()
                    .ok_or_else(|| eyre!("Missing inventory source"))?;
            }
        };
        ensure!(
            head.operation_name
                == AgentShellCommand::resolve("az rg list")?.canonical_operation_name()
                && head.will_execute
                && !head.needs_pipeline_input,
            "Expected an original Azure resource group list"
        );
        let filter = match commands.as_slice() {
            [stage] if let Some(proof) = SubscriptionFilter::lower(stage) => {
                let mut review = stage.review(&mut caller, None)?;
                // Never send an actual intermediate, its hash or its size to a policy.
                review.pipeline_input = Some(PipelineInputAuthorization {
                    shape: Vec::<Arc<AzureResourceGroup>>::SHAPE
                        .type_name()
                        .to_string(),
                    canonical_value: None,
                    value_digest: None,
                    bound_field: None,
                    resource: None,
                    provenance: ValueProvenance::new().mark_hidden(),
                });
                Some((proof, review))
            }
            _ => None,
        };
        // The ordinary row runner, its stream history and any callbacks are
        // deliberately absent from this private read.
        source.commands.truncate(stages.len());
        Ok(Self {
            source,
            stages,
            filter,
            policy: Arc::new(policy),
        })
    }

    /// Union the possible subscriptions of alternative pipelines without
    /// running any of them. An unproven branch makes the whole bound unknown.
    /// The result describes the predicates only and carries no read authority.
    pub fn possible_subscriptions<'a>(
        branches: impl IntoIterator<Item = &'a Self>,
    ) -> Option<BTreeSet<SubscriptionId>> {
        let mut branches = branches.into_iter();
        let mut possible = branches.next()?.filter.as_ref()?.0.subscriptions().clone();
        for branch in branches {
            possible.extend(branch.filter.as_ref()?.0.subscriptions());
        }
        Some(possible)
    }

    pub async fn preview(
        &self,
        parent: &Executor,
        recipient: &Executor,
    ) -> Result<SubscriptionPreview> {
        for stage in self
            .stages
            .iter()
            .chain(self.filter.iter().map(|(_, stage)| stage))
        {
            let executor = stage.scoped_executor(parent)?;
            let ask = stage
                .built_in()?
                .is_some_and(|cmd| cmd.registration.ask_by_default);
            if !matches!(
                executor
                    .preview_authorization(&stage.decision_for_executor(&executor), ask)
                    .await,
                Ok(Ok(()))
            ) {
                return Ok(SubscriptionPreview::Blocked);
            }
        }
        Ok(match self.filter.as_ref() {
            None => SubscriptionPreview::Withheld(
                "Add a direct where on id.subscription_id with a canonical literal before any other transform",
            ),
            Some((proof, _)) if proof.covered_by(&(self.policy)(recipient)?) => {
                SubscriptionPreview::Satisfied
            }
            Some(_) => SubscriptionPreview::Withheld(
                "The predicate can include subscriptions outside the recipient's scope",
            ),
        })
    }

    /// Execute the registered source with normal identity binding and final
    /// authorization. A cache hit follows the same release path as a fresh read.
    pub async fn execute(
        self,
        parent: &Executor,
        recipient: &Executor,
    ) -> Result<SubscriptionRelease> {
        self.read(parent, recipient, async |source, executor| {
            let prepared = source.prepare_read_only(executor, None).await?;
            prepared.invoke(executor).await
        })
        .await
    }

    async fn read(
        self,
        parent: &Executor,
        recipient: &Executor,
        fetch: impl AsyncFnOnce(Expression, &Executor) -> Result<CliOutput>,
    ) -> Result<SubscriptionRelease> {
        ensure!(
            self.preview(parent, recipient).await? == SubscriptionPreview::Satisfied,
            "Protected inventory withheld"
        );
        ensure!(
            !crate::shell_stream::has_publisher(),
            "Protected inventory requires a private reader"
        );
        let (filter, mut stage) = self.filter.ok_or_else(|| eyre!("Missing trusted filter"))?;
        stage.begin_attempt();
        let executor = stage.scoped_executor(parent)?;
        let raw = with_page_handler(|_| Ok(()), fetch(self.source, parent))
            .await
            .map_err(|_| eyre!("Protected inventory unavailable"))?;
        executor.cancellation().bail_if_cancelled()?;
        crate::pipeline_authorization::admit_direct(
            &executor,
            &stage.decision_for_executor(&executor),
        )
        .await?;
        let rows = raw
            .peek_facet()
            .and_then(|p| p.get::<Vec<Arc<AzureResourceGroup>>>().ok())
            .ok_or_else(|| eyre!("Protected inventory unavailable"))?;
        SubscriptionRelease::seal(filter, self.policy, rows, raw.provenance())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::AgentApprovalStore;
    use crate::CommandProfile;
    use crate::CommandProfilePolicy;
    use crate::ShellRuleExpression;
    use crate::ShellRunAs;
    use cloud_terrastodon_cache::WorkCache;
    use cloud_terrastodon_execution::AnonymousAuthenticationProvider;
    use cloud_terrastodon_execution::ExpressionSurface;
    use cloud_terrastodon_execution::OperationAuthorizationDecisionLog;
    use cloud_terrastodon_execution::OperationAuthorizationScopeContext;
    use std::sync::atomic::AtomicBool;
    use std::sync::atomic::AtomicUsize;
    use std::sync::atomic::Ordering;
    use teamy_cancellation::CancellationToken;

    const SOURCE: &str = "run-as agent | az rg list --tenant 11111111-1111-4111-8111-111111111111 --account 22222222-2222-4222-8222-222222222222";
    const A: &str = "aaaaaaaa-0000-4000-8000-000000000000";
    const B: &str = "bbbbbbbb-0000-4000-8000-000000000000";
    const C: &str = "cccccccc-0000-4000-8000-000000000000";

    fn row(sub: &str, name: &str) -> Result<Arc<AzureResourceGroup>> {
        Ok(Arc::new(AzureResourceGroup {
            id: format!("/subscriptions/{sub}/resourceGroups/{name}").parse()?,
            name: name.parse()?,
            subscription_name: "Editable".parse()?,
            tenant_id: "11111111-1111-4111-8111-111111111111".parse()?,
            location: "eastus".parse()?,
            managed_by: None,
            properties: Default::default(),
            tags: Default::default(),
        }))
    }

    fn executor(
        scope: teamy_cancellation::CancellationScope,
        store: &AgentApprovalStore,
    ) -> Result<Executor> {
        Ok(Executor::new(
            WorkCache::temporary()?,
            Arc::new(AnonymousAuthenticationProvider),
            scope,
        )
        .with_scope_context(
            OperationAuthorizationScopeContext::default()
                .with_notebook_id("fixture")
                .with_cell_id("one")
                .with_new_cell_run("manual".into())
                .with_surface(ExpressionSurface::NotebookCell),
        )
        .with_authorization_policy(Arc::new(CommandProfilePolicy::for_agent(
            CommandProfile::read_only_core()?,
            &store.load()?,
            OperationAuthorizationDecisionLog::in_memory(),
        )?)))
    }

    fn restricted(id: &str) -> String {
        format!(r#"{SOURCE} | where {{ $_.id.subscription_id == "{id}" }}"#)
    }
    fn query(text: &str) -> Result<SubscriptionQuery> {
        SubscriptionQuery::parse(text, |_| Ok(BTreeSet::from([A.parse()?, B.parse()?])))
    }

    #[tokio::test]
    async fn visibility_matrix_and_denied_source_do_no_io() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let store = AgentApprovalStore::new(temp.path().into());
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let parent = executor(scope.clone(), &store)?;
                let reviewed = query(SOURCE)?;
                assert!(matches!(
                    reviewed.preview(&parent, &parent).await?,
                    SubscriptionPreview::Withheld(_)
                ));
                for tail in [
                    "limit 1 | where id.subscription_id == \"a\"",
                    "count",
                    "where name == \"a\"",
                    "where { echo true }",
                    "where id.subscription_id == \"INVALID\"",
                ] {
                    assert!(matches!(
                        query(&format!("{SOURCE} | {tail}"))?
                            .preview(&parent, &parent)
                            .await?,
                        SubscriptionPreview::Withheld(_)
                    ));
                }
                for a in [A, B, C] {
                    let q = query(&restricted(a))?;
                    let approved = q.preview(&parent, &parent).await?;
                    assert_eq!(
                        approved == SubscriptionPreview::Satisfied,
                        a != C,
                        "{approved:?}"
                    );
                    assert!(SubscriptionQuery::possible_subscriptions([&q, &reviewed]).is_none());
                    for b in [A, B, C] {
                        let other = query(&restricted(b))?;
                        let possible =
                            SubscriptionQuery::possible_subscriptions([&q, &other]).unwrap();
                        assert_eq!(
                            possible.is_subset(&BTreeSet::from([A.parse()?, B.parse()?])),
                            a != C && b != C
                        );
                        for id in [A, B, C] {
                            assert_eq!(
                                possible.contains(&row(id, "rg")?.id.subscription_id),
                                id == a || id == b
                            );
                        }
                    }
                }
                let unsafe_host = crate::with_stream_handler(
                    |_| panic!("published private inventory"),
                    query(&restricted(A))?.read(&parent, &parent, async |_, _| {
                        panic!("read under a public stream publisher")
                    }),
                )
                .await;
                assert!(unsafe_host.is_err());
                let target = reviewed.stages.last().unwrap();
                let request =
                    target.decision_for_executor(target.scoped_executor(&parent)?.as_ref());
                let deny =
                    ShellRuleExpression::for_agent_denial(&request, &["tenant".into()], false)?;
                let saved =
                    store.enable_shell_rules(vec![target.exact_permit_rule()?, deny.clone()])?;
                let id = &saved
                    .shell_rules()
                    .iter()
                    .find(|r| r.expression.as_str() == deny.as_str())
                    .unwrap()
                    .id;
                let blocked = executor(scope, &store)?;
                let q = query(&restricted(A))?;
                assert_eq!(
                    q.preview(&blocked, &blocked).await?,
                    SubscriptionPreview::Blocked
                );
                let report = crate::AuthPreflightStage::preview(
                    target.scoped_executor(&blocked)?.as_ref(),
                    &target.command,
                    request,
                    true,
                    false,
                    "",
                )
                .await;
                assert_eq!(report.decision, "Deny");
                assert!(report.reason.contains(id.as_str()), "{report:?}");
                assert!(
                    q.read(&blocked, &blocked, async |_, _| panic!(
                        "Denied before lookup"
                    ))
                    .await
                    .is_err()
                );
                Ok(())
            })
            .await
    }

    #[tokio::test]
    async fn sealed_history_rechecks_every_page_and_exposes_only_filtered_observations()
    -> Result<()> {
        let temp = tempfile::tempdir()?;
        let store = AgentApprovalStore::new(temp.path().into());
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let parent = executor(scope, &store)?;
                let model = ShellRunAs::Agent.scoped(&parent)?;
                let reads = AtomicUsize::new(0);
                let visible = Arc::new(AtomicBool::new(true));
                let mut observations = vec![];
                let mut history = vec![];
                let mut model_deliveries = vec![];
                for extra in [false, true] {
                    let mut rows = vec![row(A, "one")?, row(A, "two")?];
                    if extra {
                        rows.insert(0, row(C, "forbidden")?);
                        rows.insert(2, row(B, "not-selected")?);
                    }
                    let gate = visible.clone();
                    let text = restricted(A).replace("az rg list", "azure resource-group list");
                    let plan = SubscriptionQuery::parse(&text, move |recipient| {
                        Ok(
                            if gate.load(Ordering::SeqCst) && recipient.caller().is_human() {
                                BTreeSet::from([A.parse()?, B.parse()?])
                            } else {
                                BTreeSet::new()
                            },
                        )
                    })?;
                    let preview = plan.preview(&parent, &parent).await?;
                    let saved = with_page_handler(
                        |_| panic!("raw page escaped"),
                        plan.read(&parent, &parent, async |mut source, host| {
                            let stage = source.review_stages(None)?.pop().unwrap();
                            let actual = stage.scoped_executor(host)?;
                            assert_eq!(actual.caller(), model.caller());
                            actual
                                .admit_explicit(&stage.decision_for_executor(&actual))
                                .await?;
                            reads.fetch_add(1, Ordering::SeqCst);
                            cloud_terrastodon_execution::publish_page(&rows)?;
                            Ok(CliOutput::facet(rows))
                        }),
                    )
                    .await?;
                    let names = saved
                        .page(&parent, 0, usize::MAX)?
                        .iter()
                        .map(|r| r.name.to_string())
                        .collect::<Vec<_>>();
                    assert_eq!(names, ["one", "two"]);
                    let error = match saved.page(&model, 0, 1) {
                        Ok(page) => {
                            model_deliveries.extend_from_slice(page);
                            String::new()
                        }
                        Err(e) => e.to_string(),
                    };
                    observations.push((
                        preview,
                        names.len(),
                        names,
                        saved.page(&parent, 0, 1)?[0].name.clone(),
                        error,
                    ));
                    history.push(saved);
                }
                assert_eq!(reads.load(Ordering::SeqCst), 2);
                assert_eq!(observations[0], observations[1]);
                assert!(model_deliveries.is_empty());
                for cached in &history {
                    assert_eq!(cached.page(&parent, 1, 1)?[0].name.to_string(), "two");
                }
                visible.store(false, Ordering::SeqCst);
                for cached in &history {
                    assert!(cached.page(&parent, 1, 1).is_err());
                }
                for diagnostic in ["forbidden C", "unavailable"] {
                    let result = query(&restricted(A))?
                        .read(&parent, &parent, async |_, _| Err(eyre!("{diagnostic}")))
                        .await;
                    assert_eq!(
                        result.err().unwrap().to_string(),
                        "Protected inventory unavailable"
                    );
                }
                assert!(row("invalid", "bad").is_err());
                let mut hidden_field = ValueProvenance::new();
                hidden_field.fields.insert(
                    cloud_terrastodon_execution::FieldProvenancePath::parse("tags")?,
                    ValueProvenance::new().mark_hidden(),
                );
                let mut malformed = row(A, "one")?;
                Arc::make_mut(&mut malformed).name = "other".parse()?;
                for output in [
                    CliOutput::facet(vec![malformed]),
                    CliOutput::facet(vec![row(A, "one")?]).with_provenance(hidden_field),
                    CliOutput::facet(vec![row(A, "one")?])
                        .with_provenance(ValueProvenance::new().mark_hidden()),
                ] {
                    assert!(
                        query(&restricted(A))?
                            .read(&parent, &parent, async |_, _| Ok(output))
                            .await
                            .is_err()
                    );
                }
                Ok(())
            })
            .await
    }
}
