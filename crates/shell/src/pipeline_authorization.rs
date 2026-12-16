use crate::{AgentShellStage, ShellVariables, result_projection::ResultProjection, shell_stream};
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::{
    FieldProvenancePath, LiveHandle, LiveHandleId, PipelineInputAuthorization, ProvenanceSource,
    ValueProvenance,
};
use eyre::Result;
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, Weak};
pub(crate) static HANDLES: LazyLock<Mutex<HashMap<LiveHandleId, Weak<dyn LiveHandle>>>> =
    LazyLock::new(Default::default);

pub(crate) fn pipeline_input(input: &CliOutput) -> PipelineInputAuthorization {
    let value = input.peek_facet();
    let shape = value
        .map(|v| v.shape().type_name().to_string())
        .unwrap_or_else(|| "opaque".into());
    let canonical = value.and_then(|v| ResultProjection::materialize(v).ok());
    let value_digest = canonical
        .as_ref()
        .map(PipelineInputAuthorization::compute_value_digest)
        .filter(|s| !s.is_empty());
    let provenance = shell_stream::handle(input).map_or_else(
        || input.provenance().clone(),
        |s| input.provenance().join(&s.provenance()),
    );
    let resource = input
        .live_handle()
        .map(|h| h.descriptor())
        .or_else(|| input.historical_receipt().cloned());
    PipelineInputAuthorization {
        shape,
        value_digest,
        canonical_value: canonical.filter(|v| {
            !provenance.has_hidden_content()
                && facet_json::to_string(v).is_ok_and(|s| s.len() <= 65536)
        }),
        resource,
        provenance,
        bound_field: None,
    }
}

impl AgentShellStage {
    pub(crate) fn bind_metadata(&mut self, input: &CliOutput) -> Result<()> {
        if let Some(handle) = input.live_handle() {
            let mut handles = HANDLES
                .lock()
                .map_err(|_| eyre::eyre!("Handle registry unavailable"))?;
            handles.retain(|_, h| h.strong_count() > 0);
            handles.insert(handle.handle_id(), std::sync::Arc::downgrade(handle));
        }
        self.pipeline_input = Some(pipeline_input(input));
        Ok(())
    }
    pub(crate) fn mark_bound_arguments(&mut self) -> Result<()> {
        if let Some(input) = &mut self.pipeline_input
            && let Some(fields) = self
                .canonical_arguments
                .as_ref()
                .and_then(|args| args.value.as_object())
        {
            for (key, _) in fields.iter() {
                let name = key.as_str();
                if fields.len() == 1 {
                    input.bound_field = Some(name.to_string());
                }
                self.argument_provenance
                    .insert(FieldProvenancePath::parse(name)?, input.provenance.clone());
            }
        }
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
    pub(crate) fn variable_name(&self) -> Option<&str> {
        self.canonical_arguments
            .as_ref()?
            .value
            .as_object()?
            .get("name")?
            .as_string()
            .map(|v| v.as_str())
    }
    pub(crate) fn bind_variables(&mut self, variables: Option<&ShellVariables>) -> Result<()> {
        if self.command == "auth preflight" {
            return Ok(());
        }
        if let Some(vars) = variables {
            for (name, value) in vars.iter() {
                if (self.command == "variable show" && self.variable_name() == Some(name))
                    || self.invocation.split('$').skip(1).any(|s| {
                        s.split(|c: char| !c.is_alphanumeric() && c != '_').next() == Some(name)
                    })
                {
                    let source = value
                        .provenance()
                        .clone()
                        .with_source(ProvenanceSource::ShellVariable { name: name.into() });
                    if let Some(fields) = self
                        .canonical_arguments
                        .as_ref()
                        .and_then(|v| v.value.as_object())
                    {
                        for (key, _) in fields.iter() {
                            let entry = self
                                .argument_provenance
                                .entry(FieldProvenancePath::parse(key.as_str())?)
                                .or_default();
                            *entry = entry.join(&source);
                        }
                    }
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use crate::{AuthPreflightReport, CloudTerrastodonShellExpression, ShellVariables};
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
                let preview = "auth preflight 'echo data | hide | disclose'";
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
                    let report = report.peek_facet().unwrap().get::<AuthPreflightReport>()?;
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
                    },
                ))?;
                let report = run(preview, &allowed).await?;
                let report = report.peek_facet().unwrap().get::<AuthPreflightReport>()?;
                assert_eq!(report.stages.last().unwrap().decision, "Deny");
                Ok(())
            })
            .await
    }
}
