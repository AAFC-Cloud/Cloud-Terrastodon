use crate::PermitCommand;
use crate::RuleEvaluationContext;
use crate::RulePhase;
use crate::SelectCommand;
use crate::ShellCommandContextRequirement;
use crate::ShellContextKind;
use crate::disclose_command::DiscloseCommand;
use crate::from_json_command::FromJsonCommand;
use crate::variable_show_command::VariableShowCommand;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::ProvenanceSource;
use cloud_terrastodon_registry::canonical_operation_name;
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
    fn matches_projection(&self, sources: &[ProvenanceSource]) -> bool {
        // Provenance also records argument origins, decoding and workspace
        // reads. Only the final projection may release a value. A second
        // projection or an intervening transformation invalidates the grant.
        let Some((ProvenanceSource::OperationOutput { operation, .. }, before)) =
            sources.split_last()
        else {
            return false;
        };
        if *operation != canonical_operation_name(SelectCommand::SHAPE) {
            return false;
        }
        let Some((ProvenanceSource::Projection { path }, upstream)) = before.split_last() else {
            return false;
        };
        if *path != self.field {
            return false;
        }
        let mut matched = false;
        for source in upstream {
            match source {
                ProvenanceSource::Projection { .. } | ProvenanceSource::Declassified { .. } => {
                    return false;
                }
                ProvenanceSource::OperationOutput { operation, .. } => {
                    if *operation == self.lineage {
                        matched = true;
                    } else if matched
                        && *operation != canonical_operation_name(VariableShowCommand::SHAPE)
                        && *operation != canonical_operation_name(FromJsonCommand::SHAPE)
                    {
                        return false;
                    }
                }
                _ => {}
            }
        }
        matched
    }

    pub(crate) fn invoke(&self, ctx: &RuleEvaluationContext) -> Result<CliOutput> {
        let Some(req) = ctx.request.as_execution() else {
            return Ok(CliOutput::none());
        };
        if DiscloseCommand::phase(&req.operation) == RulePhase::Disclosure
            && let Some(input) = &req.pipeline_input
            && input.shape == self.source_type
            && !input.provenance.predicate_tainted
            && input.provenance.fields.is_empty()
            && self.matches_projection(&input.provenance.sources)
        {
            return PermitCommand::default().invoke_in_rule_context(ctx);
        }
        Ok(CliOutput::none())
    }
}
cloud_terrastodon_registry::register_thing!(DeclassifyCommand);
cloud_terrastodon_registry::register_agent_command!(DeclassifyCommand, effects = []);
crate::register_shell_command_context!(
    DeclassifyCommand,
    ShellCommandContextRequirement::new::<DeclassifyCommand>()
        .with_required_contexts(&[ShellContextKind::RuleEvaluation])
        .with_local_rule_evaluation(true),
);
#[cfg(test)]
mod tests {
    use super::*;
    use crate::CloudTerrastodonShellExpression as Expression;
    use crate::ShellRuleEngine;
    use crate::ShellRuleEntry;
    use crate::ShellVariables;
    use crate::echo_command::EchoCommand;
    use cloud_terrastodon_cache::WorkCache;
    use cloud_terrastodon_execution::AnonymousAuthenticationProvider;
    use cloud_terrastodon_execution::CloudTerrastodonExecutor;
    use facet_value::Value;
    use std::sync::Arc;
    use teamy_cancellation::CancellationToken;

    #[tokio::test]
    async fn disclosure_requires_the_approved_source_and_single_projection() -> Result<()> {
        let policy = ShellRuleEngine::new(vec![ShellRuleEntry {
            revision: None,
            id: "projection".parse()?,
            expression: format!(
                "declassify --source-type {} --lineage {} --field name",
                Value::SHAPE.type_name(),
                canonical_operation_name(EchoCommand::SHAPE),
            )
            .parse()?,
        }]);
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope,
                ).with_authorization_policy(Arc::new(policy));
                let mut vars = ShellVariables::default();
                let source = r#"echo '{"name":"allowed","secret":"withheld"}' | from json | hide"#;
                vars.set("record", source.parse::<Expression>()?.invoke(&executor).await?)?;
                let run = async |source: &str| {
                    source.parse::<Expression>()?
                        .prepare_notebook_with_variables(&executor, Some(&vars), false).await?
                        .invoke_with_variables(&executor, &vars).await
                };
                for prefix in [source, "$record"] {
                    let result = run(&format!("{prefix} | select name | disclose")).await?;
                    assert!(!result.provenance().has_hidden_content());
                    assert_eq!(result.peek_facet().unwrap().get::<Value>()?, &Value::from("allowed"));
                    assert!(run(&format!("{prefix} | select secret | disclose")).await.is_err());
                }
                for denied in [
                    r#"value '{"name":"different source"}' | hide | select name | disclose"#,
                    r#"echo '{"name":{"name":"nested"}}' | from json | hide | select name | select name | disclose"#,
                ] {
                    assert!(run(denied).await.is_err(), "{denied}");
                }
                eyre::Ok(())
            })
            .await
    }

    #[tokio::test]
    async fn only_outer_cardinality_is_public() -> Result<()> {
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope,
                );
                let mut variables = ShellVariables::default();
                let secret = r#"value '{"items":[1,2,3]}' | hide"#.parse::<Expression>()?
                    .invoke(&executor).await?;
                variables.set("secret", secret)?;
                for (source, hidden) in [
                    ("$secret | field items | count", true),
                    ("$secret | select items | count", true),
                    ("$secret | select { $_.items } | count", true),
                    ("$secret | map { $_.items } | count", true),
                    (r#"value '{"Ok":[1,2,3]}' | hide | try | count"#, true),
                    ("value '[[1,2,3],[4]]' | hide | select 0 | count", true),
                    (r#"value '[{"name":1},{"name":2},{"name":3}]' | hide | select name | count"#, false),
                ] {
                    let result = source.parse::<Expression>()?
                        .prepare_notebook_with_variables(&executor, Some(&variables), false).await?
                        .invoke_with_variables(&executor, &variables).await?;
                    assert_eq!(result.peek_facet().unwrap().get::<usize>()?, &3);
                    assert_eq!(result.provenance().has_hidden_content(), hidden, "{source}");
                }
                eyre::Ok(())
            })
            .await
    }
}
