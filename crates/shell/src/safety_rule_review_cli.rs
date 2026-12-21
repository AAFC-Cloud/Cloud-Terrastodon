use crate::AgentApprovalStore;
use crate::AgentRuleId;
use crate::AgentRuleRecord;
use crate::CommandProfileId;
use crate::SafetyRuleReviewDecision;
use cloud_terrastodon_app::CliOutput;
use eyre::Result;
use eyre::eyre;
use facet::Facet;
use facet::Shape;
use teamy_cancellation::CancellationScope;

/// Enable, keep disabled, or delete the revision shown by `ct safety rule list`.
#[derive(Debug, Facet)]
pub struct SafetyRuleReviewArgs {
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
    pub decision: SafetyRuleReviewDecision,
}

impl SafetyRuleReviewArgs {
    pub(crate) fn invoke_with_store(
        self,
        scope: &CancellationScope,
        store: &AgentApprovalStore,
    ) -> Result<CliOutput> {
        let profile = self.profile.unwrap_or_default();
        if self.decision == SafetyRuleReviewDecision::Delete {
            let deleted = scope.with_deferral("deleting a disabled rule", |_| {
                store.delete_profile_rule(&profile, &self.id, self.revision)
            })?;
            return Ok(CliOutput::facet(deleted));
        }
        let policy = scope.with_deferral("saving a rule review", |_| {
            store.review_profile_rule(
                &profile,
                &self.id,
                self.revision,
                self.decision == SafetyRuleReviewDecision::Enable,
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
    use crate::AgentRuleState;
    use crate::SafetyRuleArgs;
    use cloud_terrastodon_execution::ExecutionOrigin;
    use teamy_cancellation::CancellationToken;

    #[test]
    fn cli_proposals_and_reviews_apply_only_after_a_human_decision() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let store = AgentApprovalStore::new(directory.path().to_path_buf());
        CancellationToken::new().with_scope(|scope| {
            let proposal = figue::from_slice::<SafetyRuleArgs>(&[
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
            proposal.invoke_with_store(&scope, &store, ExecutionOrigin::User)?;
            assert!(
                !store
                    .load()?
                    .shell_rules()
                    .iter()
                    .any(|rule| rule.id.as_str() == "limit-echo")
            );

            let review = || {
                figue::from_slice::<SafetyRuleArgs>(&[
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
                .err()
                .unwrap();
            assert!(error.to_string().contains("requires the user"));
            review()?.invoke_with_store(&scope, &store, ExecutionOrigin::User)?;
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
    }
}
