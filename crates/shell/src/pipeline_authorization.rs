use crate::AgentShellStage;
use crate::ShellVariables;
use crate::disclose_command::DiscloseCommand;
use crate::result_projection::ResultProjection;
use crate::review_respond_cli::ReviewRespondArgs;
use crate::shell_stream;
use crate::stream_consumption::StreamConsumption;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionOrigin;
use cloud_terrastodon_execution::FieldProvenancePath;
use cloud_terrastodon_execution::OperationAuthorizationDecisionRequest;
use cloud_terrastodon_execution::PipelineInputAuthorization;
use cloud_terrastodon_execution::ProvenanceSource;
use cloud_terrastodon_execution::ResourceCapabilityRight;
use cloud_terrastodon_execution::ResourceDescriptor;
use cloud_terrastodon_execution::ValueProvenance;
use cloud_terrastodon_registry::canonical_operation_name;
use eyre::Result;
use facet::Facet;

/// A direct shell operation has the same admission requirements whether it
/// operates on a plain value or starts consuming a stream.
pub(crate) async fn admit_direct(
    executor: &CloudTerrastodonExecutor,
    request: &OperationAuthorizationDecisionRequest,
) -> Result<Option<std::time::Duration>> {
    let explicit = request.operation == canonical_operation_name(DiscloseCommand::SHAPE)
        || (executor.origin() == ExecutionOrigin::Agent
            && request.operation == canonical_operation_name(ReviewRespondArgs::SHAPE));
    Ok(executor.admit_shell_request(request, explicit).await?)
}

/// A branch can materialize rows while retaining the producer's access
/// requirements. A named read must see the same resource as a pipeline read.
fn input_resource(input: &CliOutput) -> Option<ResourceDescriptor> {
    input
        .live_handle()
        .map(|handle| handle.descriptor())
        .or_else(|| input.historical_receipt().cloned())
}

pub(crate) fn pipeline_input(input: &CliOutput) -> Result<PipelineInputAuthorization> {
    let value = input.peek_facet();
    let shape = value
        .map(|v| v.shape().type_name().to_string())
        .unwrap_or_else(|| "opaque".into());
    let canonical = value.and_then(|v| ResultProjection::materialize(v).ok());
    let value_digest = canonical
        .as_ref()
        .map(PipelineInputAuthorization::compute_value_digest)
        .filter(|s| !s.is_empty());
    let mut provenance = shell_stream::handle(input).map_or_else(
        || input.provenance().clone(),
        |s| input.provenance().join(&s.provenance()),
    );
    let resource = input_resource(input);
    if let Some(operand) = value {
        for reference in ResourceDescriptor::collect_from(operand)? {
            if Some(&reference) != resource.as_ref() && !provenance.resources.contains(&reference) {
                provenance.resources.push(reference);
            }
        }
    }
    Ok(PipelineInputAuthorization {
        shape,
        value_digest,
        canonical_value: canonical.filter(|v| {
            !provenance.has_hidden_content()
                && facet_json::to_string(v).is_ok_and(|s| s.len() <= 65536)
        }),
        resource,
        provenance,
        bound_field: None,
    })
}

impl AgentShellStage {
    pub(crate) fn set_pipeline_input(
        &mut self,
        mut input: PipelineInputAuthorization,
        consumption: StreamConsumption,
    ) {
        if let Some(resource) = &mut input.resource {
            consumption.require(resource);
        }
        self.pipeline_input = Some(input);
    }

    pub(crate) fn bind_metadata(
        &mut self,
        executor: &CloudTerrastodonExecutor,
        input: &CliOutput,
        consumption: StreamConsumption,
    ) -> Result<()> {
        if let Some(handle) = input.live_handle() {
            eyre::ensure!(
                !handle.register(executor.live_handles()).revoked,
                "invalid or revoked live handle"
            );
        }
        self.set_pipeline_input(pipeline_input(input)?, consumption);
        Ok(())
    }
    pub(crate) fn mark_bound_argument(&mut self, field: &str) -> Result<()> {
        let input = self
            .pipeline_input
            .as_mut()
            .ok_or_else(|| eyre::eyre!("Missing pipeline metadata for {field}"))?;
        input.bound_field = Some(field.to_owned());
        self.argument_provenance
            .insert(FieldProvenancePath::parse(field)?, input.provenance.clone());
        Ok(())
    }

    pub(crate) fn lineage(&self) -> ValueProvenance {
        let base = self
            .pipeline_input
            .as_ref()
            .map(|p| p.provenance.clone())
            .unwrap_or_default();
        self.argument_provenance
            .values()
            .fold(base, |p, v| p.join(v))
    }
    pub(crate) fn bind_variables(
        &mut self,
        executor: &CloudTerrastodonExecutor,
        variables: Option<&ShellVariables>,
        command: &crate::shell_stage_command::ShellStageCommand,
    ) -> Result<()> {
        for (field, name) in command.variable_reads() {
            let name = name.trim();
            let Some(value) = variables.and_then(|vars| vars.get(name)) else {
                continue;
            };
            if let Some(mut resource) = input_resource(value) {
                if let Some(handle) = value.live_handle() {
                    resource = handle.register(executor.live_handles());
                }
                resource.required_rights = vec![ResourceCapabilityRight::Read];
                if !self.resources.contains(&resource) {
                    self.resources.push(resource);
                }
            }
            let source = pipeline_input(value)?
                .provenance
                .with_source(ProvenanceSource::ShellVariable { name: name.into() });
            let entry = self
                .argument_provenance
                .entry(FieldProvenancePath::parse(field)?)
                .or_default();
            *entry = entry.join(&source);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use crate::CloudTerrastodonShellExpression;
    use crate::SafetyPreflightReport;
    use crate::ShellVariables;
    use cloud_terrastodon_app::CliOutput;
    use cloud_terrastodon_cache::WorkCache;
    use cloud_terrastodon_execution::*;
    use eyre::Result;
    use std::sync::Arc;
    use teamy_cancellation::CancellationToken;
    #[tokio::test]
    async fn metadata_and_one_use_disclosure() -> Result<()> {
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope,
                );
                let mut vars = ShellVariables::default();
                vars.set(
                    "hidden",
                    CliOutput::facet(vec!["a".to_string()])
                        .with_disclosure(DisclosurePolicy::Hidden),
                )?;
                let run = async |source: &str, exec: &CloudTerrastodonExecutor| {
                    source
                        .parse::<CloudTerrastodonShellExpression>()?
                        .prepare_notebook_with_variables(exec, Some(&vars), false)
                        .await?
                        .invoke_with_variables(exec, &vars)
                        .await
                };
                for source in ["$hidden | count", "$hidden | shape"] {
                    assert!(
                        !run(source, &executor)
                            .await?
                            .provenance()
                            .has_hidden_content()
                    );
                }
                let filtered = run(r#"$hidden | where { $_ == "a" } | count"#, &executor).await?;
                assert!(
                    filtered.provenance().predicate_tainted
                        && filtered.provenance().has_hidden_content()
                );

                let source =
                    r#"echo '{"name":"secret-alpha"}' | from json | hide | select name | disclose"#;
                let preview = "safety preflight 'echo data | hide | disclose'";
                assert!(run(source, &executor).await.is_err());
                let log = Arc::new(OperationAuthorizationDecisionLog::in_memory());
                let permit_id = OperationAuthorizationPermitDetails::new_permit_id();
                let mut proposed = source
                    .parse::<CloudTerrastodonShellExpression>()?
                    .review_stages(None)?;
                proposed.extend(
                    preview
                        .parse::<CloudTerrastodonShellExpression>()?
                        .review_stages(None)?,
                );
                for stage in proposed {
                    let disclose = stage.command == "disclose";
                    let permit = OperationAuthorizationPermitDetails {
                        pipeline_match: None,
                        resource_grants: vec![],
                        granted_by: None,
                        review_tx_id: None,
                        delegatable: false,
                        permit_id: if disclose {
                            permit_id
                        } else {
                            OperationAuthorizationPermitDetails::new_permit_id()
                        },
                        operation: stage.operation_name.clone(),
                        granted_at: jiff::Timestamp::now(),
                        grant_timespan: None,
                        execution_timeout: None,
                        max_uses: disclose.then_some(1),
                        scope: OperationAuthorizationScope::GlobalForOrigin(executor.origin()),
                        argument_match: OperationAuthorizationArgumentMatch::AnyArguments,
                        approved_subspace_snapshot: stage.subspace_snapshot(),
                        rule_id: None,
                        note: None,
                    };
                    log.record_decision(OperationAuthorizationDecisionResponse::permit(permit))?;
                }
                let allowed = executor.with_authorization_policy(log.clone());
                for (exec, expected) in [(&executor, "Ask"), (&allowed, "Permit")] {
                    let report = run(preview, exec).await?;
                    let report = report
                        .peek_facet()
                        .unwrap()
                        .get::<SafetyPreflightReport>()?;
                    let last = report.stages.last().unwrap();
                    assert_eq!(last.decision, expected);
                    assert!(last.has_hidden_inputs);
                    assert_eq!(log.usage_count(permit_id)?, 0);
                }
                let output = run(source, &allowed).await?;
                assert!(!output.provenance().has_hidden_content());
                assert!(
                    output
                        .provenance()
                        .sources
                        .iter()
                        .any(|s| matches!(s, ProvenanceSource::Declassified { .. }))
                );
                assert_eq!(log.usage_count(permit_id)?, 1);
                let stage = source
                    .parse::<CloudTerrastodonShellExpression>()?
                    .review_stages(None)?
                    .pop()
                    .unwrap();
                log.record_decision(OperationAuthorizationDecisionResponse::Deny(
                    OperationAuthorizationDenyDetails {
                        decided_at: jiff::Timestamp::now(),
                        operation: stage.operation_name,
                        reason: "test denial".into(),
                        scope: OperationAuthorizationScope::GlobalForOrigin(executor.origin()),
                        rule_id: None,
                        rule_definition: None,
                    },
                ))?;
                let report = run(preview, &allowed).await?;
                let report = report
                    .peek_facet()
                    .unwrap()
                    .get::<SafetyPreflightReport>()?;
                assert_eq!(report.stages.last().unwrap().decision, "Deny");
                Ok(())
            })
            .await
    }
}
