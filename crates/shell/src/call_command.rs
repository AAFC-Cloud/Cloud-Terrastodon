use crate::AgentShellCommand;
use crate::PipelineInput;
use crate::PipelinePlanner;
use crate::PipelineStagePlan;
use crate::shell_decoded_value::ShellDecodedValue;
use crate::shell_token_stream::ShellTokenStream;
use crate::shell_variable_reference::ShellVariableReference;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::InvocationPlan;
use cloud_terrastodon_registry::PureFunction;
use cloud_terrastodon_registry::TransitiveActionSubspaceSnapshot;
use cloud_terrastodon_registry::canonical_operation_name;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;
use std::sync::LazyLock;

/// Call a registered, pure function that borrows the preceding value.
#[derive(Clone, Facet)]
pub struct CallCommand {
    /// Function label on the input type. Quote labels containing spaces.
    #[facet(figue::positional)]
    pub name: String,
}

impl PipelinePlanner for CallCommand {
    fn plan(&self, input: PipelineInput) -> Result<PipelineStagePlan> {
        ensure!(
            input.is_present(),
            "call requires a value from a previous command"
        );
        match input.into_known_shape() {
            Some(shape) => {
                let receiver = shape.source_shape().ok_or_else(|| {
                    eyre!("call requires a single reflected value with a registered input type")
                })?;
                let function = PureFunction::resolve_method(receiver, &self.name)?;
                Ok(PipelineStagePlan::Call(function))
            }
            None => {
                ensure!(
                    PureFunction::has_method(&self.name),
                    "Unknown registered function {:?}",
                    self.name
                );
                Ok(PipelineStagePlan::Invoke { output_shape: None })
            }
        }
    }
}

impl CallCommand {
    pub(crate) fn is_operation(operation: &str) -> bool {
        static NAME: LazyLock<String> =
            LazyLock::new(|| canonical_operation_name(CallCommand::SHAPE));
        operation == NAME.as_str()
    }

    /// Include the method in the same permit tree as its shell invocation.
    pub(crate) fn invocation_plan(function: &'static PureFunction) -> InvocationPlan {
        let method = InvocationPlan::from_snapshot(TransitiveActionSubspaceSnapshot {
            operation: function.method_operation(),
            subspace: "default".into(),
            direct_effects: function.effects().to_vec(),
            children: Vec::new(),
        });
        InvocationPlan::for_shape(Self::SHAPE, &[], vec![method])
    }

    pub(crate) fn resolve(&self, input: &CliOutput) -> Result<&'static PureFunction> {
        let receiver = input
            .peek_facet()
            .ok_or_else(|| eyre!("call requires a reflected value"))?;
        PureFunction::resolve_method(receiver.shape(), &self.name)
    }

    /// Format the pipeline stage, including the end-of-options marker when
    /// a label could otherwise be interpreted as a flag.
    pub fn stage(label: &str) -> String {
        let separator = if label.starts_with('-') { " -- " } else { " " };
        format!("call{separator}{}", ShellTokenStream::quote_argument(label))
    }

    /// A copyable method invocation on a named variable. Registry labels may
    /// contain spaces or other characters that require a quoted pipeline stage.
    pub fn on_variable(variable: &str, label: &str) -> String {
        if ShellVariableReference::is_name(label) {
            format!("${variable}.{label}()")
        } else {
            format!("${variable} | {}", Self::stage(label))
        }
    }

    pub(crate) fn prepare(&self) -> Result<(&'static AgentShellCommand, String, bool)> {
        ensure!(
            !self.name.trim().is_empty(),
            "call requires a function name"
        );
        let command = AgentShellCommand::for_args(self)?;
        Ok((command, Self::stage(&self.name), false))
    }

    pub(crate) fn invoke(&self, input: Option<CliOutput>) -> Result<CliOutput> {
        let input = input.ok_or_else(|| eyre!("call requires a value from a previous command"))?;
        let receiver = input
            .peek_facet()
            .ok_or_else(|| eyre!("call requires a reflected value"))?;
        let function = PureFunction::resolve_method(receiver.shape(), &self.name)?;
        let result = function
            .invoke_reflected(receiver)
            .wrap_err_with(|| format!("calling {} on {}", function.label, receiver.shape()))?;
        input.project_facet_output(CliOutput::new(ShellDecodedValue(result)))
    }
}

cloud_terrastodon_registry::register_thing!(CallCommand);
cloud_terrastodon_registry::register_agent_command!(CallCommand, effects = []);
crate::register_pipeline_planner!(CallCommand);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::AgentApprovalStore;
    use crate::CloudTerrastodonShellExpression;
    use crate::ShellVariables;
    use cloud_terrastodon_cache::WorkCache;
    use cloud_terrastodon_execution::AnonymousAuthenticationProvider;
    use cloud_terrastodon_execution::CloudTerrastodonExecutor;
    use cloud_terrastodon_execution::FieldProvenancePath;
    use cloud_terrastodon_execution::ValueProvenance;
    use cloud_terrastodon_registry::Effect;
    use cloud_terrastodon_registry::FunctionKind;
    use cloud_terrastodon_registry::FunctionTraitContract;
    use cloud_terrastodon_registry::TransitiveActionSubspaceSnapshot;
    use std::sync::Arc;
    use teamy_cancellation::CancellationToken;

    #[derive(Facet)]
    struct Work {
        action: TransitiveActionSubspaceSnapshot,
    }

    fn fail_on_invocation(_: &Work) -> Result<bool> {
        eyre::bail!("this projection cannot be invoked during planning");
    }
    cloud_terrastodon_registry::register_fn_ref!(
        Work => bool,
        kind = FunctionKind::Projection,
        label = "check action",
        trait_contract = FunctionTraitContract::Inherent,
        invoke = fail_on_invocation,
    );

    fn work() -> Work {
        Work {
            action: TransitiveActionSubspaceSnapshot {
                operation: "offline".into(),
                subspace: "inspect".into(),
                direct_effects: vec![Effect::Read],
                children: Vec::new(),
            },
        }
    }

    cloud_terrastodon_registry::register_fn_ref!(
        Work => TransitiveActionSubspaceSnapshot,
        kind = FunctionKind::Projection,
        label = "snapshot",
        trait_contract = FunctionTraitContract::Inherent,
        infallible = |work: &Work| work.action.clone(),
    );

    #[test]
    fn row_methods_validate_receivers_and_result_fields_before_any_row_exists() -> Result<()> {
        use crate::ShellPipelineShape;
        use cloud_terrastodon_azure::ContainerRegistry;
        use cloud_terrastodon_azure::ContainerRegistryId;
        let mut variables = ShellVariables::default();
        variables.set(
            "registries",
            CliOutput::facet(Vec::<ContainerRegistry>::new()),
        )?;
        variables.set("rows", CliOutput::facet(Vec::<Work>::new()))?;
        variables.set("groups", CliOutput::facet(Vec::<Vec<Work>>::new()))?;

        let source = r#"$registries | map { $_ | call "registry endpoint" | select id }"#;
        let expr: CloudTerrastodonShellExpression = source.parse()?;
        let plan = expr.preview_plan(false, Some(&variables))?;
        let Some(ShellPipelineShape::Projection { fields, list: true }) = plan.output_shape else {
            panic!("expected a keyed mapping")
        };
        assert!(
            fields
                .iter()
                .any(|(field, shape)| field == "value" && shape.is_type::<ContainerRegistryId>())
        );
        let stages = expr.review_notebook_with_variables(&variables)?.unwrap();
        assert_eq!(
            stages
                .iter()
                .map(|s| s.command.as_str())
                .collect::<Vec<_>>(),
            ["variable show", "map", "call", "select"]
        );
        assert!(
            stages[2].subspace_snapshot().children[0]
                .operation
                .ends_with("::ContainerRegistry::registry endpoint")
        );

        for (source, expected) in [
            ("$rows | select { $_.snapshot().operation }", "Vec<String>"),
            ("$rows | select { $1.action.read_only() }", "Vec<bool>"),
            (
                "$rows | select { $_ | call snapshot | call read_only }",
                "Vec<bool>",
            ),
            (
                "$rows | select { name = $_.snapshot().operation, ok = $_.action.read_only() } | select ok",
                "Vec<bool>",
            ),
            (
                "$rows | select { $_.action.read_only() && $_.snapshot().read_only() }",
                "Vec<bool>",
            ),
        ] {
            let expr: CloudTerrastodonShellExpression = source.parse()?;
            expr.preview_plan(false, Some(&variables))?;
            assert_eq!(
                expr.notebook_output_type(Some(&variables)).as_deref(),
                Some(expected),
                "{source}"
            );
        }
        for (source, invalid) in [
            ("$rows | map { $_ | call read_only }", "read_only"),
            (
                "$rows | select { $_ | call snapshot | select missing }",
                "missing",
            ),
            ("$rows | where { $_.action.unknown() }", "unknown"),
            (
                "$rows | extend { added = $_.snapshot().missing }",
                "missing",
            ),
            ("$rows | map { a = 1, b = $_.bad_method() }", "bad_method"),
            (
                "$rows | map { $_.action.read_only() && $_.snapshot().missing }",
                "missing",
            ),
            (
                "$groups | select { $_ | map { $3.snapshot().missing } }",
                "missing",
            ),
            (
                r#"$registries | map { $_ | call "registry endpoint" | select nope } | shape"#,
                "nope",
            ),
        ] {
            let expr: CloudTerrastodonShellExpression = source.parse()?;
            let Err(error) = expr.preview_plan(false, Some(&variables)) else {
                panic!("accepted {source}");
            };
            assert!(
                format!("{error:#}").contains(invalid),
                "{source}: {error:#}"
            );
        }
        Ok(())
    }

    #[tokio::test]
    async fn row_methods_execute_on_the_reflected_item_and_shape_never_invokes_them() -> Result<()>
    {
        let dir = tempfile::tempdir()?;
        let store = AgentApprovalStore::new(dir.path().to_owned());
        let mut variables = ShellVariables::default();
        let ordered = ["discarded", "zeta", "alpha", "zeta", "beta"].map(|name| {
            let mut row = work();
            row.action.operation = name.into();
            if name == "discarded" {
                row.action.direct_effects = vec![Effect::Write];
            }
            row
        });
        variables.set("ordered", CliOutput::facet(ordered))?;
        variables.set("rows", CliOutput::facet(vec![work()]))?;
        variables.set("groups", CliOutput::facet(vec![vec![work()]]))?;
        variables.set(
            "private",
            CliOutput::facet(vec![work()]).with_provenance(ValueProvenance::new().mark_hidden()),
        )?;
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope,
                );
                for (source, expected) in [
                    (
                        "$rows | select { $_.snapshot().operation }",
                        Some(r#"["offline"]"#),
                    ),
                    (
                        "$rows | select { $_ | call snapshot | call read_only }",
                        Some("[true]"),
                    ),
                    (
                        "$private | select { $_.action.read_only() }",
                        Some("[true]"),
                    ),
                    (
                        "$groups | select { $_ | select { $3.action.read_only() } }",
                        Some("[[true]]"),
                    ),
                    (
                        "$ordered | where { $_.action.read_only() } | sort action.operation | unique | reverse | last 2 | limit 1 | select { $_.snapshot().operation }",
                        Some(r#"["beta"]"#),
                    ),
                    (
                        "$ordered | find alpha | select 0 | call snapshot | select operation",
                        Some(r#""alpha""#),
                    ),
                    (
                        "$private | where { $_.action.read_only() } | limit 1 | select { $_.snapshot().operation }",
                        Some(r#"["offline"]"#),
                    ),
                    (r#"$rows | map { $_ | call "check action" } | shape"#, None),
                ] {
                    let expression = source.parse::<CloudTerrastodonShellExpression>()?;
                    let output = expression
                        .prepare_notebook_with_variables_in(
                            &executor,
                            Some(&variables),
                            false,
                            &store,
                        )
                        .await?
                        .invoke_with_variables_in(&executor, &variables, &store)
                        .await?;
                    if let Some(expected) = expected {
                        let actual = facet_json::peek_to_string(output.peek_facet().unwrap())?;
                        assert_eq!(actual, expected, "{source}");
                        assert_eq!(
                            output.provenance().has_hidden_content(),
                            source.starts_with("$private")
                        );
                    } else {
                        assert!(
                            output
                                .peek_facet()
                                .unwrap()
                                .get::<Vec<crate::ShellShapeType>>()
                                .is_ok()
                        );
                    }
                }
                eyre::Ok(())
            })
            .await
    }

    #[tokio::test]
    async fn a_rule_can_deny_the_reviewed_method_inside_a_filtered_row_before_invocation()
    -> Result<()> {
        use crate::RuleTarget;
        let directory = tempfile::tempdir()?;
        let rules = AgentApprovalStore::new(directory.path().to_owned());
        let mut variables = ShellVariables::default();
        variables.set("rows", CliOutput::facet(vec![work()]))?;
        let command = r#"$rows | limit 1 | select { $_ | call "check action" }"#;
        let entries = command
            .parse::<CloudTerrastodonShellExpression>()?
            .review_notebook_with_variables(&variables)?
            .unwrap();
        let planned = entries.last().unwrap().subspace_snapshot();
        let method = &planned.children[0].operation;
        assert!(method.ends_with("Work::check action"));
        let deny = format!(
            r#"if {{ $request.subspace_snapshot.children[0].operation | is '"{method}"' }} {{ deny --reason "blocked row function" }}"#
        );
        rules.enable_test_reads()?;
        let proposed = rules.propose_rule(
            &Default::default(),
            None,
            RuleTarget::Execute,
            deny.parse()?,
            None,
        )?;
        rules.review_rule(&proposed.id, proposed.current.revision, true)?;
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope,
                )
                .with_authorization_policy(Arc::new(rules.load()?.shell_rule_engine()?));
                let prepared = command
                    .parse::<CloudTerrastodonShellExpression>()?
                    .prepare_notebook_with_variables_in(&executor, Some(&variables), false, &rules)
                    .await?;
                let denied = prepared
                    .invoke_with_variables_in(&executor, &variables, &rules)
                    .await
                    .unwrap_err();
                let message = format!("{denied:#}");
                assert!(message.contains("blocked row function"), "{message}");
                assert!(
                    !message.contains("cannot be invoked during planning"),
                    "{message}"
                );
                eyre::Ok(())
            })
            .await
    }

    #[derive(Facet)]
    struct OtherReceiver;

    cloud_terrastodon_registry::register_fn_ref!(
        OtherReceiver => bool,
        kind = FunctionKind::Projection,
        label = "read_only",
        trait_contract = FunctionTraitContract::Inherent,
        infallible = |_: &OtherReceiver| false,
    );

    #[tokio::test]
    async fn approvals_preflight_and_rules_use_the_same_method_and_reject_a_receiver_change()
    -> Result<()> {
        use crate::RuleTarget;
        use crate::RuleTestResult;
        use crate::RuleVerdict;
        use crate::SafetyPreflightArgs;
        use crate::SafetyPreflightReport;
        use crate::shell_variable_access::ShellVariableAccess;
        let dir = tempfile::tempdir()?;
        let store = AgentApprovalStore::new(dir.path().to_owned());
        let mut variables = ShellVariables::default();
        variables.set("snapshot", CliOutput::facet(work().action))?;
        variables.set("items", CliOutput::facet(vec![work().action]))?;
        let source = "$snapshot | call READ_ONLY";
        let review = source
            .parse::<CloudTerrastodonShellExpression>()?
            .review_notebook_with_variables(&variables)?
            .unwrap();
        let planned = review[1].subspace_snapshot();
        assert!(planned.is_read_only());
        assert!(!planned.has_effects());
        let [child] = planned.children.as_slice() else {
            panic!("expected one method")
        };
        assert!(
            child
                .operation
                .ends_with("::TransitiveActionSubspaceSnapshot::read_only")
        );
        let mut previous = planned.clone();
        previous.children.clear();
        assert!(previous.covers(&planned).is_err());
        let rule = format!(
            r#"if {{ $request.subspace_snapshot.children[0].operation | is '"{}"' }} {{ deny --reason "private method" }}"#,
            child.operation
        );
        let rule = store.propose_rule(
            &Default::default(),
            None,
            RuleTarget::Disclose,
            rule.parse()?,
            None,
        )?;
        store.review_rule(&rule.id, rule.current.revision, true)?;
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope,
                );
                for (expression, deferred) in [
                    (source, false),
                    ("$items | select { $_ | call read_only }", false),
                    ("$items | map { $_.read_only() }", false),
                    ("$items | where { $_.read_only() }", false),
                    ("$items | select 0 | call read_only", true),
                ] {
                    let preview = SafetyPreflightArgs {
                        expression: expression.into(),
                    }
                    .invoke(&executor, Some(&variables), &store)
                    .await?;
                    let report = preview
                        .peek_facet()
                        .unwrap()
                        .get::<SafetyPreflightReport>()?;
                    let stage = report.stages.last().unwrap();
                    if deferred {
                        assert_eq!(stage.decision, "Deferred");
                        assert!(stage.subspace_snapshot.is_none());
                    } else {
                        assert_eq!(stage.subspace_snapshot.as_ref(), Some(&planned));
                    }
                }
                for test in [
                    format!("{source} | safety test"),
                    format!("safety test '{source}'"),
                    "$items | map { $_ | call read_only } | safety test".into(),
                    "safety test '$items | select { $_.read_only() }'".into(),
                ] {
                    let result = test
                        .parse::<CloudTerrastodonShellExpression>()?
                        .prepare_notebook_with_variables_in(
                            &executor,
                            Some(&variables),
                            false,
                            &store,
                        )
                        .await?
                        .invoke_in(
                            &executor,
                            &store,
                            ShellVariableAccess::ReadOnly(&variables),
                            None,
                            None,
                        )
                        .await?;
                    let rows = result.peek_facet().unwrap().get::<Vec<RuleTestResult>>()?;
                    assert_eq!(rows[0].disclose, RuleVerdict::Abstain);
                    let method = rows.last().unwrap();
                    assert_eq!(method.execute, RuleVerdict::Abstain);
                    assert_eq!(method.disclose, RuleVerdict::Deny);
                }
                let prepared = source
                    .parse::<CloudTerrastodonShellExpression>()?
                    .prepare_notebook_with_variables_in(&executor, Some(&variables), false, &store)
                    .await?;
                assert_eq!(prepared.stages()[1].subspace_snapshot(), planned);
                variables.set("snapshot", CliOutput::facet(OtherReceiver))?;
                let changed = source
                    .parse::<CloudTerrastodonShellExpression>()?
                    .review_notebook_with_variables(&variables)?
                    .unwrap();
                assert!(planned.covers(&changed[1].subspace_snapshot()).is_err());
                let failure = prepared
                    .invoke_with_variables_in(&executor, &variables, &store)
                    .await
                    .err()
                    .unwrap();
                assert!(
                    format!("{failure:#}").contains("changed after review"),
                    "{failure:#}"
                );
                eyre::Ok(())
            })
            .await
    }

    #[tokio::test]
    async fn notebook_methods_and_explicit_calls_share_the_review_and_use_a_borrowed_field()
    -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = AgentApprovalStore::new(dir.path().to_owned());
        let mut variables = ShellVariables::default();
        variables.set("work", CliOutput::facet(work()))?;
        let mut provenance = ValueProvenance::new();
        provenance.fields.insert(
            FieldProvenancePath::new("direct_effects")?,
            ValueProvenance::new().mark_hidden(),
        );
        variables.set(
            "restricted",
            CliOutput::facet(work().action).with_provenance(provenance),
        )?;
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope,
                );
                for source in [
                    "$work.action.read_only()",
                    "var show work | select action | call read_only",
                ] {
                    let expression: CloudTerrastodonShellExpression = source.parse()?;
                    assert_eq!(
                        expression.notebook_output_type(Some(&variables)).as_deref(),
                        Some("bool")
                    );
                    let stages = source
                        .parse::<CloudTerrastodonShellExpression>()?
                        .review_notebook_with_variables(&variables)?
                        .unwrap();
                    assert_eq!(
                        stages
                            .iter()
                            .map(|s| s.command.as_str())
                            .collect::<Vec<_>>(),
                        ["variable show", "select", "call"]
                    );
                    assert_eq!(stages[2].invocation, "call read_only");
                    let result = expression
                        .prepare_notebook_with_variables_in(
                            &executor,
                            Some(&variables),
                            false,
                            &store,
                        )
                        .await?
                        .invoke_with_variables_in(&executor, &variables, &store)
                        .await?;
                    assert!(*result.peek_facet().unwrap().get::<bool>()?);
                }
                assert!(
                    variables
                        .get("work")
                        .unwrap()
                        .peek_facet()
                        .unwrap()
                        .get::<Work>()?
                        .action
                        .is_read_only()
                );
                let restricted = "$restricted.transitive_effects()"
                    .parse::<CloudTerrastodonShellExpression>()?
                    .prepare_notebook_with_variables_in(&executor, Some(&variables), false, &store)
                    .await?
                    .invoke_with_variables_in(&executor, &variables, &store)
                    .await?;
                assert!(restricted.provenance().predicate_tainted);
                assert!(restricted.provenance().has_hidden_content());

                let label = CallCommand::on_variable("work", "check action");
                let inspect =
                    format!("{label} | shape").parse::<CloudTerrastodonShellExpression>()?;
                let result = inspect
                    .prepare_notebook_with_variables_in(&executor, Some(&variables), false, &store)
                    .await?
                    .invoke_with_variables_in(&executor, &variables, &store)
                    .await?;
                assert!(result.peek_facet().is_some());
                let invalid = "$work.read_only()".parse::<CloudTerrastodonShellExpression>()?;
                assert!(invalid.review_notebook_with_variables(&variables).is_err());
                eyre::Ok(())
            })
            .await
    }

    #[test]
    fn result_inherits_disclosure_restrictions_and_function_failures_keep_the_cause() -> Result<()>
    {
        let input =
            CliOutput::facet(work().action).with_provenance(ValueProvenance::new().mark_hidden());
        let result = CallCommand {
            name: "transitive_effects".into(),
        }
        .invoke(Some(input))?;
        assert!(result.provenance().has_hidden_content());
        assert_eq!(
            result.peek_facet().unwrap().get::<Vec<Effect>>()?,
            &[Effect::Read]
        );
        let failing = CallCommand {
            name: "check action".into(),
        };
        let Err(error) = failing.invoke(Some(CliOutput::facet(work()))) else {
            panic!("expected failure")
        };
        assert!(format!("{error:#}").contains("cannot be invoked during planning"));
        Ok(())
    }
}
