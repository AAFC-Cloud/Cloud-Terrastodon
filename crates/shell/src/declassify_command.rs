use crate::disclose_command::DiscloseCommand;
use crate::{
    PermitCommand, RuleEvaluationContext, RulePhase, ShellCommandContextRequirement,
    ShellContextKind,
};
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::ProvenanceSource;
use eyre::Result;
use facet::Facet;
/// Release only a single authenticated projection.
#[derive(Clone, Facet)]
pub struct DeclassifyCommand {
    #[facet(figue::named)]
    pub source_type: String,
    #[facet(figue::named)]
    pub lineage: String,
    #[facet(figue::named)]
    pub field: String,
}
impl DeclassifyCommand {
    pub(crate) fn invoke(&self, ctx: &RuleEvaluationContext) -> Result<CliOutput> {
        let req = &ctx.request;
        if DiscloseCommand::phase(&req.operation) == RulePhase::Disclosure
            && let Some(input) = &req.pipeline_input
            && input.shape == self.source_type
            && !input.provenance.predicate_tainted
            && input.provenance.fields.is_empty()
            && matches!(input.provenance.sources.as_slice(),[ProvenanceSource::OperationOutput{operation,..},ProvenanceSource::Projection{path},ProvenanceSource::OperationOutput{operation:select,..}] if operation==&self.lineage && path==&self.field && select==&cloud_terrastodon_registry::canonical_operation_name(crate::SelectCommand::SHAPE))
        {
            return PermitCommand::default().invoke_in_rule_context(ctx);
        }
        Ok(CliOutput::none())
    }
}
cloud_terrastodon_registry::register_thing!(DeclassifyCommand);
cloud_terrastodon_registry::register_agent_command!(DeclassifyCommand, ask_by_default: false, effects = []);
crate::register_shell_command_context!(
    DeclassifyCommand,
    ShellCommandContextRequirement::new::<DeclassifyCommand>()
        .with_required_contexts(&[ShellContextKind::RuleEvaluation])
        .with_local_rule_evaluation(true),
);
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CloudTerrastodonShellExpression, SelectCommand, ShellRuleEngine, ShellRuleEntry};
    use cloud_terrastodon_execution::{
        ExecutionOrigin, OperationAuthorizationDecision, PipelineInputAuthorization,
        ValueProvenance,
    };
    use cloud_terrastodon_registry::canonical_operation_name;
    use jiff::Timestamp;
    use teamy_cancellation::CancellationToken;
    #[tokio::test]
    async fn exact_projection_only() -> Result<()> {
        let expr: CloudTerrastodonShellExpression = "echo hello".parse()?;
        let mut req = expr
            .single_stage()?
            .to_decision_request(ExecutionOrigin::Agent, Default::default());
        req.operation = canonical_operation_name(DiscloseCommand::SHAPE);
        let engine = ShellRuleEngine::new(vec![ShellRuleEntry {
            id: "projection".parse()?,
            expression: "declassify --source-type text --lineage inventory --field name".parse()?,
        }]);
        CancellationToken::new()
            .with_async_scope(async |scope| {
                for path in ["name", "secret"] {
                    req.pipeline_input = Some(PipelineInputAuthorization {
                        shape: "text".into(),
                        canonical_value: None,
                        value_digest: None,
                        resource: None,
                        bound_field: None,
                        provenance: ValueProvenance::new()
                            .mark_hidden()
                            .with_source(ProvenanceSource::OperationOutput {
                                operation: "inventory".into(),
                                tool_call_id: None,
                            })
                            .with_source(ProvenanceSource::Projection { path: path.into() })
                            .with_source(ProvenanceSource::OperationOutput {
                                operation: canonical_operation_name(SelectCommand::SHAPE),
                                tool_call_id: None,
                            }),
                    });
                    assert_eq!(
                        matches!(
                            engine.evaluate_at(&req, Timestamp::now(), &scope).await?,
                            OperationAuthorizationDecision::Permit(_)
                        ),
                        path == "name"
                    );
                }
                eyre::Ok(())
            })
            .await
    }
}
