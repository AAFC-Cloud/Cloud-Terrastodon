use crate::AgentApprovalStore;
use crate::AgentRuleId;
use crate::AgentRuleRecord;
use crate::AgentRuleReviewDecision;
use crate::CommandProfileId;
use cloud_terrastodon_app::CliOutput;
use eyre::Result;
use eyre::eyre;
use facet::Facet;
use facet::Shape;
use teamy_cancellation::CancellationScope;

/// Enable, keep disabled, or delete the revision shown by `ct agent rule list`.
#[derive(Debug, Facet)]
pub struct AgentRuleReviewArgs {
    /// Profile containing this revision. Omit for the active profile.
    #[facet(figue::named)]
    pub profile: Option<CommandProfileId>,
    /// The rule's stable ID.
    #[facet(figue::positional)]
    pub id: AgentRuleId,
    /// The revision being reviewed.
    #[facet(figue::named)]
    pub revision: u32,
    /// Choose enable, keep-disabled, or delete.
    #[facet(figue::named)]
    pub decision: AgentRuleReviewDecision,
}

impl AgentRuleReviewArgs {
    pub(crate) fn invoke_with_store(
        self,
        scope: &CancellationScope,
        store: &AgentApprovalStore,
    ) -> Result<CliOutput> {
        let profile = self.profile.unwrap_or_default();
        if self.decision == AgentRuleReviewDecision::Delete {
            let deleted = scope.with_deferral("deleting a disabled Agent Chat rule", |_| {
                store.delete_profile_rule(&profile, &self.id, self.revision)
            })?;
            return Ok(CliOutput::facet(deleted));
        }
        let policy = scope.with_deferral("saving an Agent Chat rule review", |_| {
            store.review_profile_rule(
                &profile,
                &self.id,
                self.revision,
                self.decision == AgentRuleReviewDecision::Enable,
            )
        })?;
        let record = policy
            .profile_records(&profile)?
            .iter()
            .find(|record| record.id == self.id)
            .ok_or_else(|| {
                eyre!(
                    "reviewed rule {} was missing from the saved policy",
                    self.id
                )
            })?;
        Ok(CliOutput::facet(record.clone()))
    }

    pub(crate) fn static_source_shape(&self) -> &'static Shape {
        AgentRuleRecord::SHAPE
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::AgentArgs;
    use crate::AgentRuleState;
    use cloud_terrastodon_execution::ExecutionOrigin;
    use teamy_cancellation::CancellationToken;

    #[tokio::test]
    async fn cli_proposals_and_reviews_apply_only_after_a_human_decision() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let store = AgentApprovalStore::new(directory.path().to_path_buf());
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let proposal = figue::from_slice::<AgentArgs>(&[
                    "rule",
                    "add",
                    "--id",
                    "limit-echo",
                    "--command",
                    "echo",
                    "--action",
                    "deny",
                ])
                .into_result()?
                .get();
                proposal
                    .invoke_with_store(&scope, &store, ExecutionOrigin::User)
                    .await?;
                assert!(
                    !store
                        .load()?
                        .shell_rules()
                        .iter()
                        .any(|rule| rule.id.as_str() == "limit-echo")
                );

                let review = || {
                    figue::from_slice::<AgentArgs>(&[
                        "rule",
                        "review",
                        "limit-echo",
                        "--revision",
                        "1",
                        "--decision",
                        "enable",
                    ])
                    .into_result()
                    .map(|parsed| parsed.get())
                };
                let error = review()?
                    .invoke_with_store(&scope, &store, ExecutionOrigin::Agent)
                    .await
                    .err()
                    .unwrap();
                assert!(error.to_string().contains("requires the user"));
                review()?
                    .invoke_with_store(&scope, &store, ExecutionOrigin::User)
                    .await?;
                let policy = store.load()?;
                assert!(
                    policy
                        .shell_rules()
                        .iter()
                        .any(|rule| rule.id.as_str() == "limit-echo")
                );
                let reviewed = policy
                    .rule_records()
                    .iter()
                    .find(|rule| rule.id.as_str() == "limit-echo")
                    .unwrap();
                assert_eq!(reviewed.current.state, AgentRuleState::Enabled);
                Ok(())
            })
            .await
    }
}
