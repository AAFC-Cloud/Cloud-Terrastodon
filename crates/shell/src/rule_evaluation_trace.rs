use crate::CommandProfileId;
use crate::RuleAuditWitness;
use crate::RuleCheckMode;
use crate::RuleContribution;
use crate::RuleEvaluationOutcome;
use crate::RulePolicySnapshot;
use crate::RuleRevisionRef;
use crate::ShellRuleEntry;
use crate::rule_policy_snapshot::linked_registry_fingerprint;

#[derive(Default)]
pub(crate) struct RuleEvaluationTrace {
    pub contributions: Vec<RuleContribution>,
    pub rules: Option<Vec<RuleRevisionRef>>,
    pub outcomes: Vec<RuleEvaluationOutcome>,
    pub multiple_rule_sets: bool,
}
impl RuleEvaluationTrace {
    pub fn begin<'a>(&mut self, rules: impl Iterator<Item = &'a ShellRuleEntry>) {
        if self.rules.is_some() {
            self.multiple_rule_sets = true;
        } else {
            let rules: Vec<_> = rules.map(RuleRevisionRef::from).collect();
            self.outcomes = vec![RuleEvaluationOutcome::NotEvaluated; rules.len()];
            self.rules = Some(rules);
        }
    }

    pub fn outcome(&mut self, index: usize, outcome: RuleEvaluationOutcome) {
        if !self.multiple_rule_sets {
            if let Some(current) = self.outcomes.get_mut(index) {
                *current = outcome;
            }
        }
    }

    pub fn witness(
        &self,
        profile: &CommandProfileId,
        mode: RuleCheckMode,
    ) -> eyre::Result<Option<(RulePolicySnapshot, RuleAuditWitness)>> {
        if self.multiple_rule_sets {
            return Ok(None);
        }
        let Some(rules) = &self.rules else {
            return Ok(None);
        };
        let snapshot = RulePolicySnapshot {
            schema: 1,
            engine_version: env!("CARGO_PKG_VERSION").to_owned(),
            profile: profile.clone(),
            linked_registry_sha256: linked_registry_fingerprint(),
            ordered_rules: rules.clone(),
        };
        let witness = RuleAuditWitness {
            snapshot_id: snapshot.id()?,
            mode,
            outcomes: self.outcomes.clone(),
            snapshot: None,
        };
        Ok(Some((snapshot, witness)))
    }
}
