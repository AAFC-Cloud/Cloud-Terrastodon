use crate::AgentShellCommand;
use crate::RuleDecisionScopeArg;
use crate::RuleEvaluationContext;
use crate::ShellCommandContextRequirement;
use crate::ShellContextKind;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::OperationAuthorizationDecisionResponse;
use cloud_terrastodon_execution::OperationAuthorizationDenyDetails;
use cloud_terrastodon_execution::OperationAuthorizationScope;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::SingleActionSubspace;
use eyre::Report;
use eyre::Result;
use eyre::bail;
use eyre::ensure;
use facet::Facet;
use facet::Shape;
use jiff::Timestamp;

/// Emit an authorization denial for the evaluated request inside rule evaluation.
#[derive(Debug, Clone, Facet)]
pub struct DenyCommand {
    /// Human-readable reason explaining why the operation was denied.
    #[facet(figue::named)]
    pub reason: String,
    /// Abstain at and after this fixed instant.
    #[facet(figue::named, default)]
    pub until: Option<Timestamp>,
    /// Scope boundary for this denial (`global`, `thread`, `turn`, or `tool-call`). Defaults to `global`.
    #[facet(figue::named)]
    pub scope: Option<RuleDecisionScopeArg>,
}

impl DenyCommand {
    /// Validate static flag invariants without requiring a live rule-evaluation context.
    pub fn validate_flags(&self) -> Result<()> {
        ensure!(
            !self.reason.trim().is_empty(),
            "deny --reason cannot be blank"
        );
        Ok(())
    }

    pub(crate) fn prepare(&self) -> Result<(&'static AgentShellCommand, String, bool)> {
        self.validate_flags()?;
        let command = AgentShellCommand::for_args(self)?;
        Ok((command, command.name.clone(), false))
    }

    pub(crate) fn invoke_in_rule_context(
        self,
        context: &RuleEvaluationContext,
    ) -> Result<CliOutput> {
        self.validate_flags()?;
        if self.until.is_some_and(|end| context.now >= end) {
            return Ok(CliOutput::none());
        }
        let scope = match self.scope {
            Some(scope) => scope
                .resolve_for_origin(context.request.origin(), context.request.scope_context())?,
            None => OperationAuthorizationScope::Global,
        };
        let details = OperationAuthorizationDenyDetails {
            decided_at: context.now,
            operation: context.request.operation().to_owned(),
            reason: self.reason,
            scope,
            rule_id: context.rule_id.clone(),
            rule_definition: None,
        };
        context.emit_decision(OperationAuthorizationDecisionResponse::Deny(
            details.clone(),
        ))?;
        Ok(CliOutput::facet(details))
    }
}

impl Operation for DenyCommand {
    type Subspace = SingleActionSubspace;
    type Output = OperationAuthorizationDenyDetails;
    type Error = Report;

    const OPERATION_SHAPE: &'static Shape = Self::SHAPE;

    fn inspect_arguments<F, R>(&self, inspect: F) -> R
    where
        F: FnOnce(Peek<'_, '_>) -> R,
    {
        inspect(Peek::new(self))
    }

    fn subspace(&self) -> Self::Subspace {
        SingleActionSubspace::Default
    }

    fn subspace_spec(_subspace: Self::Subspace) -> ActionSubspaceSpec {
        ActionSubspaceSpec::leaf(&[])
    }

    fn validate(&self) -> Result<(), Self::Error> {
        self.validate_flags()
    }

    fn invoke<'a>(self, _executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async {
            bail!("deny requires the rule-evaluation context");
        })
    }
}

cloud_terrastodon_registry::register_thing!(DenyCommand);
cloud_terrastodon_registry::register_agent_command!(DenyCommand, effects = []);
crate::register_shell_command_context!(
    DenyCommand,
    ShellCommandContextRequirement::new::<DenyCommand>()
        .with_required_contexts(&[ShellContextKind::RuleEvaluation])
        .with_local_rule_evaluation(true),
);

#[cfg(test)]
mod tests {
    use super::DenyCommand;
    use crate::RuleDecisionScopeArg;
    use crate::RuleEvaluationContext;
    use cloud_terrastodon_execution::ExecutionOrigin;
    use cloud_terrastodon_execution::OperationAuthorizationDecisionRequest;
    use cloud_terrastodon_execution::OperationAuthorizationScope;
    use cloud_terrastodon_execution::OperationAuthorizationScopeContext;
    use eyre::Result;
    use jiff::Timestamp;

    #[test]
    fn rejects_blank_reason_and_emits_scoped_denial() -> Result<()> {
        assert!(
            DenyCommand {
                reason: "   ".to_owned(),
                until: None,
                scope: None,
            }
            .validate_flags()
            .is_err()
        );

        let now = Timestamp::UNIX_EPOCH;
        let request = OperationAuthorizationDecisionRequest {
            caller: None,
            argument_provenance: Default::default(),
            pipeline_input: None,
            resources: Vec::new(),
            operation: "example::Operation".to_owned(),
            argument_shapes: vec!["example::Operation".to_owned()],
            canonical_arguments: None,
            presented_arguments: None,
            subspace_snapshot: None,
            origin: ExecutionOrigin::Agent,
            scope_context: OperationAuthorizationScopeContext::default().with_turn_id("turn-9"),
            parent_permit: None,
        };
        let context = RuleEvaluationContext::new(request, Some("deny-rule".to_owned()), now);
        let output = DenyCommand {
            reason: "explicit tenant required".to_owned(),
            until: None,
            scope: Some(RuleDecisionScopeArg::Turn),
        }
        .invoke_in_rule_context(&context)?;
        assert!(output.peek_facet().is_some());

        let Some(cloud_terrastodon_execution::OperationAuthorizationDecision::Deny(details)) =
            context.decision()?
        else {
            eyre::bail!("expected emitted deny decision");
        };
        assert_eq!(details.decided_at, now);
        assert_eq!(details.operation, "example::Operation");
        assert_eq!(details.reason, "explicit tenant required");
        assert_eq!(
            details.scope,
            OperationAuthorizationScope::Turn("turn-9".to_owned())
        );
        assert_eq!(details.rule_id.as_deref(), Some("deny-rule"));
        Ok(())
    }
}
