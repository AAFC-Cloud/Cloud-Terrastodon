use crate::AgentApprovalPolicy;
use crate::AgentApprovalRule;
use crate::AgentApprovalStore;
use crate::AgentShellCommand;
use crate::AgentShellStageEvaluation;
use crate::FileOpenMode;
use crate::OpenCommand;
use crate::RuleHistory;
use crate::ShellCommandArgsSnapshot;
use crate::ShellRuleExpression;
use crate::ShellStageGlobalArgs;
use cloud_terrastodon_execution::CallerPrincipal;
use cloud_terrastodon_execution::CanonicalOperationArguments;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionOrigin;
use cloud_terrastodon_execution::FieldProvenancePath;
use cloud_terrastodon_execution::InvocationPlan;
use cloud_terrastodon_execution::OperationAuthorizationDecisionLog;
use cloud_terrastodon_execution::OperationAuthorizationDecisionRequest;
use cloud_terrastodon_execution::OperationAuthorizationScopeContext;
use cloud_terrastodon_execution::PipelineInputAuthorization;
use cloud_terrastodon_execution::PresentedOperationArguments;
use cloud_terrastodon_execution::ResolvedAuthenticationScope;
use cloud_terrastodon_execution::ValueProvenance;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::TransitiveActionSubspaceSnapshot;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use jiff::Timestamp;
use std::borrow::Cow;
use std::collections::BTreeMap;

/// The command and explicit arguments considered at a pipeline's approval boundary.
#[derive(Debug, Clone, Eq, PartialEq, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct AgentShellStage {
    /// Stable only for this prepared occurrence and a verified resume of it.
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub(crate) attempt_id: Option<uuid::Uuid>,
    /// Effective caller requested by an earlier run-as stage in this statement.
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub run_as: Option<crate::ShellRunAs>,
    #[facet(default,skip_serializing_if=Vec::is_empty)]
    pub resources: Vec<cloud_terrastodon_execution::ResourceDescriptor>,
    #[facet(default)]
    pub argument_provenance: BTreeMap<FieldProvenancePath, ValueProvenance>,
    #[facet(default)]
    pub pipeline_input: Option<PipelineInputAuthorization>,
    #[facet(default, skip_serializing_if = Vec::is_empty)]
    pub required_contexts: Vec<crate::ShellContextKind>,
    pub command: String,
    /// Canonical Facet type name of the operation backing this stage.
    pub operation_name: String,
    pub invocation: String,
    pub arguments: BTreeMap<String, String>,
    /// Transitive canonical Facet type names reachable from this stage's argument shape.
    #[facet(default)]
    pub argument_shapes: Vec<String>,
    /// Canonical structural representation of this stage's parsed/resolved arguments.
    #[facet(skip, opaque, default)]
    pub canonical_arguments: Option<CanonicalOperationArguments>,
    /// Human presentation metadata (alias/GUID choices) produced during canonicalization.
    #[facet(skip, opaque, default)]
    pub presented_arguments: Option<PresentedOperationArguments>,
    /// Reflected snapshot of the parsed command argument struct for structured UI views.
    #[facet(skip, opaque, default)]
    pub args_snapshot: Option<ShellCommandArgsSnapshot>,
    /// Type inspection can use a stage's output shape without invoking it.
    pub will_execute: bool,
    /// Live registration metadata, never trusted from a persisted review.
    #[facet(skip, default)]
    pub(crate) streams_rows: bool,
    /// Registered CLI preparation may open a credential session. A chat
    /// proposal carries only locally canonicalized selectors until approval.
    #[facet(skip, default)]
    pub(crate) deferred_preparation: bool,
    #[facet(skip, opaque, default)]
    pub(crate) invocation_plan: Option<InvocationPlan>,
    pub notes: Vec<String>,
    #[facet(skip, opaque, default)]
    pub resolved_scope: Option<ResolvedAuthenticationScope>,
    /// Review this stage once its concrete arguments have been bound.
    #[facet(default)]
    pub needs_pipeline_input: bool,
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub rule_change: Option<ShellRuleExpression>,
    /// Per-stage cancellation bounds (`--stop-after-duration`, `--stop-after`).
    #[facet(default, skip_serializing_if = ShellStageGlobalArgs::is_empty)]
    pub global_args: ShellStageGlobalArgs,
}

impl AgentShellStage {
    /// Allocate once per prepared occurrence. Only a verified chat resume
    /// supplies an existing ID. Never assign an ID to a reusable row template.
    pub(crate) fn begin_attempt(&mut self) {
        self.attempt_id.get_or_insert_with(uuid::Uuid::new_v4);
    }

    pub fn is_caller_transition(&self) -> bool {
        self.operation_name
            == cloud_terrastodon_registry::canonical_operation_name(crate::RunAsCommand::SHAPE)
    }

    pub(crate) fn is_call(&self) -> bool {
        crate::CallCommand::is_operation(&self.operation_name)
    }

    /// A receiver-dependent method has no concrete target to authorize yet.
    pub fn awaits_method(&self) -> bool {
        self.needs_pipeline_input && self.is_call()
    }

    /// The owner of resources published before the producer starts executing.
    pub(crate) fn effective_caller(&self, parent: &CloudTerrastodonExecutor) -> CallerPrincipal {
        self.run_as.map_or_else(
            || parent.caller().clone(),
            |target| target.caller(parent.caller()),
        )
    }

    /// Resolve the same caller for authorization previews, preparation and dispatch.
    pub(crate) fn scoped_executor<'a>(
        &self,
        parent: &'a CloudTerrastodonExecutor,
        rule_store: &AgentApprovalStore,
    ) -> Result<Cow<'a, CloudTerrastodonExecutor>> {
        match self.run_as {
            Some(target) if parent.caller().is_human() => {
                Ok(Cow::Owned(target.scoped(parent, rule_store)?))
            }
            _ => Ok(Cow::Borrowed(parent)),
        }
    }

    /// These operations go through executor admission at dispatch. Preview
    /// and review must not consume a use from the decision log.
    pub fn requires_mod_admission(&self) -> bool {
        self.operation_name.starts_with("ctmp/") || self.command.starts_with("mod ")
    }

    pub(crate) fn require_active(&self, snapshot: &cloud_terrastodon_mods::Snapshot) -> Result<()> {
        if let Some(command) = self.built_in()? {
            snapshot.require_builtin(command.mod_id(), &self.command)
        } else {
            let key = self
                .operation_name
                .split('/')
                .nth(2)
                .ok_or_else(|| eyre::eyre!("missing provider key"))?;
            snapshot.require_active(key)
        }
    }

    pub fn built_in(&self) -> Result<Option<&'static AgentShellCommand>> {
        if self.operation_name.starts_with("ctmp/") {
            return Ok(None);
        }
        AgentShellCommand::resolve(&self.command).map(Some)
    }

    pub(crate) fn require_context(
        &self,
        context: &crate::CloudTerrastodonShellContext,
    ) -> Result<()> {
        if let Some(command) = self.built_in()? {
            return command.require_context(context);
        }
        ensure!(
            !context.has(crate::ShellContextKind::RuleEvaluation),
            "provider unavailable during rule evaluation"
        );
        for required in &self.required_contexts {
            ensure!(
                context.has(*required),
                "{} requires {required}",
                self.command
            );
        }
        Ok(())
    }

    /// Only executing commands declared to read service data qualify for a read grant.
    pub fn read_scope(&self) -> Result<Option<&ResolvedAuthenticationScope>> {
        let Some(command) = self.built_in()? else {
            return Ok(None);
        };
        let is_read_only = self.is_read_only()?;
        Ok(self.resolved_scope.as_ref().filter(|_| {
            self.will_execute && is_read_only && command.registration.effects().next().is_some()
        }))
    }

    fn opens_for_read(&self) -> bool {
        self.command == "open"
            && self
                .args_snapshot
                .as_ref()
                .and_then(|a| a.peek_facet())
                .and_then(|v| v.get::<OpenCommand>().ok())
                .is_some_and(|a| a.mode == FileOpenMode::Read)
    }
    pub(crate) fn is_read_only(&self) -> Result<bool> {
        if !self.will_execute || self.opens_for_read() {
            return Ok(true);
        }
        if let Some(plan) = &self.invocation_plan {
            return Ok(plan.is_read_only());
        }
        Ok(AgentShellCommand::resolve(&self.command)?.is_read_only())
    }

    pub(crate) fn require_effect_free_inspection(&self) -> Result<()> {
        let command = AgentShellCommand::resolve(&self.command)?;
        ensure!(
            command.registration.effects().next().is_none()
                && !self
                    .invocation_plan
                    .as_ref()
                    .is_some_and(InvocationPlan::has_effects),
            "{} declares effects and cannot replace a pipeline with a metadata inspection",
            self.command,
        );
        Ok(())
    }

    pub(crate) fn show_invocation_plan(&mut self) {
        fn describe(plan: &InvocationPlan, path: &str, notes: &mut Vec<String>) {
            if !plan.direct_effects().is_empty() {
                let effects = plan
                    .direct_effects()
                    .iter()
                    .map(|effect| match effect {
                        Effect::Read => "read",
                        Effect::Write => "write",
                        Effect::Solicit => "solicit",
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                notes.push(format!("{path} · {effects}"));
            }
            for child in plan.children() {
                let name = child
                    .operation()
                    .rsplit("::")
                    .next()
                    .unwrap_or(child.operation());
                describe(child, &format!("{path} → {name}"), notes);
            }
        }
        if let Some(plan) = &self.invocation_plan {
            describe(plan, &self.command, &mut self.notes);
        }
    }

    /// Enforce read-only admission independently of saved approval rules.
    pub(crate) fn require_read_only(&self) -> Result<()> {
        ensure!(
            self.is_read_only()?,
            "{} is unavailable in read-only mode",
            self.command
        );
        Ok(())
    }

    /// Return the crawled transitive action subspace snapshot for this stage,
    /// falling back to a leaf snapshot synthesized from registered command effects.
    pub fn subspace_snapshot(&self) -> TransitiveActionSubspaceSnapshot {
        self.invocation_plan
            .as_ref()
            .map(InvocationPlan::to_snapshot)
            .unwrap_or_else(|| {
                let direct_effects = AgentShellCommand::resolve(&self.command)
                    .inspect_err(|error| {
                        tracing::warn!(error = %format!("{error:#}"), "Resolving shell subspace effects failed");
                    })
                    .ok()
                    .map(|command| {
                        command
                            .registration
                            .effects()
                            .filter(|effect| !self.opens_for_read() || *effect == Effect::Read)
                            .collect()
                    })
                    .unwrap_or_default();
                TransitiveActionSubspaceSnapshot {
                    operation: self.operation_name.clone(),
                    subspace: "default".to_owned(),
                    direct_effects,
                    children: Vec::new(),
                }
            })
    }

    pub fn decision_for_executor(
        &self,
        executor: &CloudTerrastodonExecutor,
    ) -> OperationAuthorizationDecisionRequest {
        let mut request =
            self.to_decision_request(executor.origin(), executor.scope_context().clone());
        request.caller = Some(executor.caller().clone());
        request
    }
    /// Build the typed authorization decision request representing this stage.
    pub fn to_decision_request(
        &self,
        origin: ExecutionOrigin,
        scope_context: OperationAuthorizationScopeContext,
    ) -> OperationAuthorizationDecisionRequest {
        let mut scope_context = scope_context;
        scope_context.attempt_id = self.attempt_id;
        let mut argument_provenance = self.argument_provenance.clone();
        let mut pipeline_input = self.pipeline_input.clone();
        // Control provenance is retained on the stage for branch resume. A
        // durable grant hashes actual arguments, so attach the restriction to
        // the concrete operand instead of inventing a "condition" field.
        if let Some(input) = &mut pipeline_input
            && let Some(field) = &input.bound_field
            && field != "condition"
            && let Some(control) = argument_provenance.remove("condition")
        {
            input.provenance = input.provenance.join(&control);
            if input.provenance.has_hidden_content() {
                input.canonical_value = None;
            }
            if let Some(value) = argument_provenance.get_mut(field.as_str()) {
                *value = value.join(&control);
            }
        }
        OperationAuthorizationDecisionRequest {
            caller: Some(CallerPrincipal::from_scope(origin, &scope_context)),
            argument_provenance,
            pipeline_input,
            resources: self.resources.clone(),
            operation: self.operation_name.clone(),
            argument_shapes: self.argument_shapes.clone(),
            canonical_arguments: self.canonical_arguments.clone(),
            presented_arguments: self.presented_arguments.clone(),
            subspace_snapshot: (!self.awaits_method()).then(|| self.subspace_snapshot()),
            origin,
            scope_context,
            parent_permit: None,
        }
    }

    /// Permit this command when its canonical argument values match structurally.
    pub fn exact_permit_rule(&self) -> Result<ShellRuleExpression> {
        self.exact_shell_rule(AgentApprovalRule::Allow)
    }

    /// Build a `ct` shell authorization rule matching this stage's operation and
    /// canonical arguments with the requested decision action.
    pub fn exact_shell_rule(&self, action: AgentApprovalRule) -> Result<ShellRuleExpression> {
        ShellRuleExpression::for_operation_decision(
            &self.operation_name,
            self.canonical_arguments.as_ref(),
            action,
        )
    }

    pub(crate) fn pin_exact_arguments_from(&mut self, stage: &Self) -> Result<()> {
        ensure!(
            self.command == stage.command,
            "resolved arguments changed the shell command"
        );
        self.arguments = stage.arguments.clone();
        self.canonical_arguments = stage.canonical_arguments.clone();
        self.presented_arguments = stage.presented_arguments.clone();
        self.args_snapshot = stage.args_snapshot.clone();
        Ok(())
    }

    pub fn evaluate(&self, policy: &AgentApprovalPolicy) -> Result<AgentShellStageEvaluation> {
        self.evaluate_with_log(policy, &Default::default(), None, Timestamp::now())
    }

    /// Evaluate this stage against `policy` and an optional [`OperationAuthorizationDecisionLog`]
    /// at deterministic instant `now` without consuming permit uses.
    pub fn evaluate_with_log(
        &self,
        policy: &AgentApprovalPolicy,
        scope_context: &OperationAuthorizationScopeContext,
        decision_log: Option<&OperationAuthorizationDecisionLog>,
        now: Timestamp,
    ) -> Result<AgentShellStageEvaluation> {
        self.evaluate_with_history(policy, scope_context, decision_log, now, None)
    }

    pub(crate) fn evaluate_with_history(
        &self,
        policy: &AgentApprovalPolicy,
        scope_context: &OperationAuthorizationScopeContext,
        decision_log: Option<&OperationAuthorizationDecisionLog>,
        now: Timestamp,
        history: Option<&RuleHistory>,
    ) -> Result<AgentShellStageEvaluation> {
        // Reject a saved built-in command that is no longer registered.
        self.built_in()?;
        let history = history.filter(|_| {
            self.will_execute && !self.needs_pipeline_input && !self.is_caller_transition()
        });
        Ok(AgentShellStageEvaluation {
            evaluation: policy.evaluate_stage_with_log(
                self,
                scope_context,
                decision_log,
                now,
                history,
            )?,
            stage: self.clone(),
        })
    }
}
