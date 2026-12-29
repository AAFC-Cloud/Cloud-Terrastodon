use crate::AgentApprovalStore;
use crate::AgentRuleId;
use crate::CommandProfileId;
use crate::RuleCheckId;
use crate::RuleCheckMode;
use crate::RuleContribution;
use crate::RuleHistoryEntry;
use crate::RuleHistoryObserver;
use crate::RulePolicySnapshot;
use crate::RuleVerdict;
use crate::rule_evaluation_trace::RuleEvaluationTrace;
use cloud_terrastodon_execution::AuthorizationDecisionRequest;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use std::collections::HashMap;
use std::fs;
use std::fs::File;
use std::fs::OpenOptions;
use std::io::ErrorKind;
use std::io::Read;
use std::io::Seek;
use std::io::SeekFrom;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::SystemTime;
use tempfile::NamedTempFile;

/// Recent invocation metadata for one workspace, shared by its chat and
/// notebook hosts. This file is deliberately independent of the decision
/// log: rotating it can never issue, consume or revoke a permit.
#[derive(Debug, Clone)]
pub struct RuleHistory {
    directory: PathBuf,
    observer: Option<Arc<dyn RuleHistoryObserver>>,
}

impl AgentApprovalStore {
    pub fn history(&self) -> RuleHistory {
        RuleHistory {
            directory: self.directory().to_owned(),
            observer: self.history_observer.clone(),
        }
    }
}

impl RuleHistory {
    /// Bound the on-disk log independently of the number of open notebooks.
    const MAX_BYTES: u64 = 2 * 1024 * 1024;
    pub const LIMIT: usize = 500;

    pub(crate) fn record(
        &self,
        request: &AuthorizationDecisionRequest,
        profile: &CommandProfileId,
        decision: RuleVerdict,
        contributions: Vec<RuleContribution>,
    ) {
        self.record_entry(request, profile, decision, contributions, None);
    }

    pub(crate) fn record_audited(
        &self,
        request: &AuthorizationDecisionRequest,
        profile: &CommandProfileId,
        decision: RuleVerdict,
        trace: RuleEvaluationTrace,
        mode: RuleCheckMode,
    ) {
        let audit = match trace.witness(profile, mode) {
            Ok(audit) => audit,
            Err(error) => {
                tracing::warn!(error = %format!("{error:#}"), "Could not identify policy snapshot");
                None
            }
        };
        self.record_entry(request, profile, decision, trace.contributions, audit);
    }

    fn record_entry(
        &self,
        request: &AuthorizationDecisionRequest,
        profile: &CommandProfileId,
        decision: RuleVerdict,
        contributions: Vec<RuleContribution>,
        audit: Option<(RulePolicySnapshot, crate::RuleAuditWitness)>,
    ) {
        let Some(mut entry) =
            RuleHistoryEntry::from_request(request, profile, decision, contributions)
        else {
            return;
        };
        let snapshot = audit.map(|(snapshot, witness)| {
            entry.audit = Some(witness);
            snapshot
        });
        if let Some(observer) = &self.observer {
            let mut observed = entry.clone();
            if let Some(audit) = &mut observed.audit {
                audit.snapshot = snapshot.clone();
            }
            observer.checked(&observed, (!request.has_hidden_inputs()).then_some(request));
        }
        if let Err(error) = self.append_with_snapshot(&entry, snapshot.as_ref()) {
            // A history write failure cannot change a live decision, including
            // one that has already consumed a limited-use permit.
            tracing::warn!(error = %format!("{error:#}"), "Could not save rule history");
        }
    }

    #[cfg(test)]
    fn append(&self, entry: &RuleHistoryEntry) -> Result<()> {
        self.append_with_snapshot(entry, None)
    }

    fn append_with_snapshot(
        &self,
        entry: &RuleHistoryEntry,
        snapshot: Option<&RulePolicySnapshot>,
    ) -> Result<()> {
        let mut line = facet_json::to_string(entry)?;
        line.push('\n');
        ensure!(
            line.len() as u64 <= Self::MAX_BYTES / 2,
            "Rule history entry exceeds the retention limit"
        );
        fs::create_dir_all(&self.directory)?;
        let lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(self.directory.join("rule-history.lock"))?;
        lock.lock().wrap_err("Locking rule history")?;
        if let Some(snapshot) = snapshot
            && let Err(error) = self.retain_snapshot(snapshot)
        {
            // Retain the check and unresolved reference; history failure is not authority.
            tracing::warn!(error = %format!("{error:#}"), "Could not save policy snapshot");
        }
        let path = self.directory.join("rule-history.ndjson");
        let mut file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&path)?;
        let length = file.seek(SeekFrom::End(0))?;
        if length > 0 {
            file.seek(SeekFrom::End(-1))?;
            let mut last = [0_u8];
            file.read_exact(&mut last)?;
            if last[0] != b'\n' || length + line.len() as u64 > Self::MAX_BYTES {
                // Recover a torn tail and compact under the same lock. Publish
                // only complete records, keeping the previous file on failure.
                let start = length.saturating_sub(Self::MAX_BYTES / 2);
                file.seek(SeekFrom::Start(start))?;
                let mut recent = Vec::new();
                file.read_to_end(&mut recent)?;
                drop(file);
                let mut replacement = NamedTempFile::new_in(&self.directory)?;
                for (index, record) in recent.split_inclusive(|b| *b == b'\n').enumerate() {
                    if (start == 0 || index != 0) && record.ends_with(b"\n") {
                        replacement.write_all(record)?;
                    }
                }
                replacement.write_all(line.as_bytes())?;
                replacement
                    .persist(&path)
                    .wrap_err("Publishing compacted rule history")?;
                return Ok(());
            }
        }
        file.write_all(line.as_bytes())?;
        Ok(())
    }

    /// Read committed, bounded metadata. Invalid or torn records do not become
    /// authoritative definitions; a missing snapshot stays visibly unresolved.
    fn snapshots(&self) -> Result<Vec<RulePolicySnapshot>> {
        let path = self.directory.join("rule-policy-snapshots.ndjson");
        let mut file = match File::open(path) {
            Ok(file) => file,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(error.into()),
        };
        ensure!(
            file.metadata()?.len() <= Self::MAX_BYTES,
            "Policy snapshot file exceeds retention limit"
        );
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)?;
        Ok(bytes
            .split_inclusive(|byte| *byte == b'\n')
            .filter(|line| line.ends_with(b"\n"))
            .filter_map(|line| facet_json::from_slice(line).ok())
            .collect())
    }

    // Called under the existing writer lock; atomically replace only when a new
    // definition set appears. Both count and bytes are bounded. Rotation may
    // leave old checks with an explicit unavailable snapshot, never a current
    // definition substituted by name.
    fn retain_snapshot(&self, snapshot: &RulePolicySnapshot) -> Result<()> {
        let id = snapshot.id()?;
        let mut snapshots = self.snapshots()?;
        if snapshots
            .iter()
            .any(|prior| prior.id().is_ok_and(|prior_id| prior_id == id))
        {
            return Ok(());
        }
        snapshots.push(snapshot.clone());
        let mut lines = Vec::new();
        let mut total = 0_u64;
        for snapshot in snapshots.iter().rev().take(Self::LIMIT) {
            let mut line = facet_json::to_string(snapshot)?;
            line.push('\n');
            let length = line.len() as u64;
            if total + length > Self::MAX_BYTES {
                break;
            }
            total += length;
            lines.push(line);
        }
        ensure!(!lines.is_empty(), "Policy snapshot exceeds retention limit");
        let mut replacement = NamedTempFile::new_in(&self.directory)?;
        for line in lines.iter().rev() {
            replacement.write_all(line.as_bytes())?;
        }
        replacement
            .persist(self.directory.join("rule-policy-snapshots.ndjson"))
            .wrap_err("Publishing policy snapshots")?;
        Ok(())
    }

    /// Cheap change detection for open history tabs across processes.
    /// The append length catches changes within the filesystem's clock tick.
    pub fn revision(&self) -> Result<Option<(SystemTime, u64)>> {
        match fs::metadata(self.directory.join("rule-history.ndjson")) {
            Ok(metadata) => Ok(Some((metadata.modified()?, metadata.len()))),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error).wrap_err("Checking rule history for changes"),
        }
    }

    /// Return the latest distinct checks, newest first. Admission often
    /// inspects a prepared request more than once before consuming permission.
    /// Preserve changes in the decision, profile, matched rules and effects.
    pub fn recent(&self, profile: Option<&CommandProfileId>) -> Result<Vec<RuleHistoryEntry>> {
        self.matching(profile, None, None)
    }

    pub(crate) fn matching(
        &self,
        profile: Option<&CommandProfileId>,
        rule: Option<&AgentRuleId>,
        check: Option<RuleCheckId>,
    ) -> Result<Vec<RuleHistoryEntry>> {
        let lock = match File::open(self.directory.join("rule-history.lock")) {
            Ok(file) => file,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(error).wrap_err("Opening rule history lock"),
        };
        lock.lock_shared().wrap_err("Reading rule history")?;
        let bytes = match fs::read(self.directory.join("rule-history.ndjson")) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(error).wrap_err("Loading rule history"),
        };
        let snapshots: HashMap<_, _> = self
            .snapshots()
            .unwrap_or_else(|error| {
                tracing::warn!(error = %format!("{error:#}"), "Could not read policy snapshots");
                Vec::new()
            })
            .into_iter()
            .filter_map(|snapshot| snapshot.id().ok().map(|id| (id, snapshot)))
            .collect();
        drop(lock);
        let mut entries: Vec<RuleHistoryEntry> = Vec::new();
        let mut latest = HashMap::new();
        // A record is committed by its trailing newline. A partial final
        // UTF-8 codepoint is harmless and is repaired on the next write.
        let Some(end) = bytes.iter().rposition(|byte| *byte == b'\n') else {
            return Ok(entries);
        };
        for line in bytes[..end].rsplit(|byte| *byte == b'\n') {
            let mut entry: RuleHistoryEntry =
                facet_json::from_slice(line).wrap_err("Reading a saved rule history entry")?;
            entry.check_id.resolve_legacy(line)?;
            if let Some(audit) = &mut entry.audit {
                audit.snapshot = snapshots
                    .get(&audit.snapshot_id)
                    .filter(|snapshot| {
                        snapshot.profile == entry.profile
                            && snapshot.ordered_rules.len() == audit.outcomes.len()
                    })
                    .cloned();
            }
            let selected = profile.is_none_or(|id| *id == entry.profile)
                && rule
                    .is_none_or(|id| entry.contributions.iter().any(|matched| &matched.id == id));
            if let Some(id) = check {
                // A specific link can address a repeated check even if its
                // row is grouped under a newer identical check in the list.
                if entry.check_id == id {
                    if selected {
                        entries.push(entry);
                    }
                    break;
                }
                continue;
            }
            if let Some(attempt) = entry.attempt_id {
                let key = (attempt, entry.phase, entry.call, entry.run);
                if !selected {
                    // Do not coalesce two checks separated by a change to
                    // another profile, even in a single-profile view.
                    latest.remove(&key);
                    continue;
                }
                if let Some(&index) = latest.get(&key) {
                    let prior: &RuleHistoryEntry = &entries[index];
                    if prior.profile == entry.profile
                        && prior.decision == entry.decision
                        && prior.origin == entry.origin
                        && prior.operation == entry.operation
                        && prior.method == entry.method
                        && prior.argument_shapes == entry.argument_shapes
                        && prior.contributions == entry.contributions
                        && prior.audit == entry.audit
                        && prior.effects == entry.effects
                    {
                        continue;
                    }
                }
                latest.insert(key, entries.len());
            }
            if selected {
                entries.push(entry);
            }
            if entries.len() == Self::LIMIT {
                break;
            }
        }
        entries.sort_by_key(|entry| std::cmp::Reverse(entry.checked_at));
        Ok(entries)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CloudTerrastodonShellExpression;
    use crate::NotebookCellId;
    use crate::NotebookId;
    use crate::RulePhase;
    use crate::SafetyHistoryArgs;
    use cloud_terrastodon_execution::ExecutionOrigin;
    use cloud_terrastodon_execution::ExpressionSurface;
    use cloud_terrastodon_execution::OperationAuthorizationDecisionLog;
    use cloud_terrastodon_execution::OperationAuthorizationDecisionRequest;
    use cloud_terrastodon_execution::OperationAuthorizationScopeContext;
    use cloud_terrastodon_execution::OperationExecutionResultDisclosureAuthorizationDecisionRequest;
    use cloud_terrastodon_execution::ResultDisclosureOutcomeKind;
    use jiff::Timestamp;
    use teamy_cancellation::CancellationToken;
    use uuid::Uuid;

    fn request(
        notebook: NotebookId,
        cell: NotebookCellId,
    ) -> Result<OperationAuthorizationDecisionRequest> {
        let mut stages = "echo private-input"
            .parse::<CloudTerrastodonShellExpression>()?
            .review_stages(None)?;
        stages[0].begin_attempt();
        Ok(stages[0].to_decision_request(
            ExecutionOrigin::User,
            OperationAuthorizationScopeContext::default()
                .with_notebook_id(notebook.to_string())
                .with_cell_id(cell.to_string())
                .with_new_cell_run("omit-this-digest".into())
                .with_surface(ExpressionSurface::NotebookCell),
        ))
    }

    #[tokio::test]
    async fn live_checks_are_private_grouped_by_attempt_and_filtered_by_resolved_profile()
    -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = AgentApprovalStore::new(dir.path().into());
        let profile = CommandProfileId::new("reviewer")?;
        store.create_profile(profile.clone(), None)?;
        let policy = store.activate_profile(&profile)?;
        let active = policy.profile(&CommandProfileId::default())?;
        let book = NotebookId::new();
        let cell = NotebookCellId::new();
        let request = request(book, cell)?;
        let history = store.history();
        let log = OperationAuthorizationDecisionLog::in_memory();
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let now = Timestamp::now();
                active.evaluate_sync(&request, &[], Some(&log), now, &scope)?;
                active
                    .verdict(
                        &AuthorizationDecisionRequest::execution(request.clone()),
                        now,
                        &scope,
                    )
                    .await?;
                assert!(history.recent(None)?.is_empty());
                for _ in 0..2 {
                    active.review_notebook(&request, &log, &history, now, &scope)?;
                }
                eyre::Ok(())
            })
            .await?;
        let preview = SafetyHistoryArgs {
            profile: Some(CommandProfileId::default()),
            ..Default::default()
        };
        let initial = preview.list(&store)?;
        assert_eq!(initial.len(), 1);
        assert_eq!(initial[0].profile, profile);
        assert_eq!(initial[0].notebook, Some(book));
        assert_eq!(initial[0].cell, Some(cell));
        assert!(initial[0].run.is_some());
        assert_eq!(initial[0].decision, RuleVerdict::Ask);
        let exec_request = AuthorizationDecisionRequest::execution(request.clone());
        let disclosure_request = AuthorizationDecisionRequest::result_disclosure(
            OperationExecutionResultDisclosureAuthorizationDecisionRequest::from_execution_request(
                request.clone(),
                ResultDisclosureOutcomeKind::Output,
                None,
                1,
                false,
                None,
            ),
        );
        history.record(&exec_request, &profile, RuleVerdict::Ask, vec![]);
        let latest = preview.list(&store)?;
        // Legacy no-witness checks must not hide a check with known revisions.
        assert_eq!(latest.len(), 2);
        assert_ne!(latest[0].check_id, initial[0].check_id);
        assert!(latest[0].audit.is_none());
        assert!(latest[1].audit.is_some());
        let exact = SafetyHistoryArgs {
            check: Some(initial[0].check_id),
            ..Default::default()
        };
        assert_eq!(exact.list(&store)?, initial);
        history.record(
            &exec_request,
            &profile,
            RuleVerdict::Permit,
            vec![RuleContribution {
                id: "human-reads".parse()?,
                verdict: RuleVerdict::Permit,
            }],
        );
        history.record(&disclosure_request, &profile, RuleVerdict::Deny, vec![]);
        history.record(
            &exec_request,
            &CommandProfileId::base(),
            RuleVerdict::Ask,
            vec![],
        );
        let reopened = AgentApprovalStore::new(dir.path().into());
        let rows = preview.list(&reopened)?;
        assert_eq!(rows.len(), 4);
        assert_eq!(rows[0].phase, RulePhase::Disclosure);
        assert_eq!(rows[1].decision, RuleVerdict::Permit);
        assert_eq!(rows[2].decision, RuleVerdict::Ask);
        let mut matched = SafetyHistoryArgs {
            rule: Some("human-reads".parse()?),
            ..preview
        };
        assert_eq!(matched.list(&reopened)?, vec![rows[1].clone()]);
        matched.check = Some(rows[2].check_id);
        assert!(matched.list(&reopened)?.is_empty());
        matched.rule = None;
        assert_eq!(matched.list(&reopened)?, vec![rows[2].clone()]);
        assert_eq!(SafetyHistoryArgs::default().list(&reopened)?.len(), 5);
        let text = fs::read_to_string(dir.path().join("rule-history.ndjson"))?;
        for excluded in [
            "private-input",
            "omit-this-digest",
            "canonical_arguments",
            "presented_arguments",
        ] {
            assert!(!text.contains(excluded));
        }
        Ok(())
    }

    #[tokio::test]
    async fn audit_retains_exact_revisions_and_short_circuit_order_without_rule_literals()
    -> Result<()> {
        use crate::RuleCheckMode;
        use crate::RuleEvaluationOutcome as Outcome;
        use crate::ShellRuleEngine;
        let dir = tempfile::tempdir()?;
        let store = AgentApprovalStore::new(dir.path().into());
        let profile_id = CommandProfileId::base();
        let history = store.history();
        let tagged = AuthorizationDecisionRequest::execution(request(
            NotebookId::new(),
            NotebookCellId::new(),
        )?);
        let abstain_id: AgentRuleId = "audit-abstain".parse()?;
        let deny_id: AgentRuleId = "audit-deny".parse()?;
        let suffix_id: AgentRuleId = "audit-suffix".parse()?;
        let abstain = store.propose_shell_rule(
            Some(&abstain_id),
            r#"if { $request.origin | is '"agent"' } { deny --reason "synthetic-rule-secret" }"#
                .parse()?,
            None,
        )?;
        store.review_rule(&abstain_id, abstain.current.revision, true)?;
        let deny = store.propose_shell_rule(
            Some(&deny_id),
            r#"deny --reason "synthetic-deny-secret""#.parse()?,
            None,
        )?;
        store.review_rule(&deny_id, deny.current.revision, true)?;
        let suffix = store.propose_shell_rule(Some(&suffix_id), "permit".parse()?, None)?;
        store.review_rule(&suffix_id, suffix.current.revision, true)?;
        let before = store.load()?.shell_rule_engine()?;
        let revision = deny.current.revision;
        for _ in 0..3 {
            let (decision, trace) = ShellRuleEngine::explain_audited(
                CancellationToken::new().with_async_scope(async |scope| {
                    before
                        .evaluate_rules(&tagged, Timestamp::now(), &scope)
                        .await
                }),
            )
            .await;
            assert!(matches!(
                decision?,
                cloud_terrastodon_execution::OperationAuthorizationDecision::Deny(_)
            ));
            history.record_audited(
                &tagged,
                &profile_id,
                RuleVerdict::Deny,
                trace,
                RuleCheckMode::AdmissionInspect,
            );
        }
        let initial = history.recent(None)?.remove(0);
        let witness = initial.audit.as_ref().unwrap();
        let snapshot = witness.snapshot.as_ref().unwrap();
        let position = |id: &AgentRuleId| {
            snapshot
                .ordered_rules
                .iter()
                .position(|rule| &rule.id == id)
                .unwrap()
        };
        assert_eq!(witness.outcomes[position(&abstain_id)], Outcome::Abstain);
        assert_eq!(witness.outcomes[position(&deny_id)], Outcome::Deny);
        assert_eq!(
            witness.outcomes[position(&suffix_id)],
            Outcome::NotEvaluated
        );
        assert_eq!(
            snapshot.ordered_rules[position(&deny_id)].revision,
            Some(revision)
        );
        assert_eq!(history.snapshots()?.len(), 1);
        assert!(snapshot.ordered_rules.last().unwrap().mandatory_baseline);

        // Pending revision must not replace the actually enabled definition.
        let revised = store.propose_shell_rule(Some(&deny_id), "require-review".parse()?, None)?;
        let pending = store.load()?.shell_rule_engine()?;
        assert_eq!(
            pending
                .rules()
                .iter()
                .find(|rule| rule.id == deny_id)
                .unwrap()
                .revision,
            Some(revision)
        );
        store.review_rule(&deny_id, revised.current.revision, false)?;
        store.delete_rule(&deny_id, revised.current.revision)?;
        let after = store.load()?.shell_rule_engine()?;
        let (decision, trace) = ShellRuleEngine::explain_audited(
            CancellationToken::new().with_async_scope(async |scope| {
                after
                    .evaluate_rules(&tagged, Timestamp::now(), &scope)
                    .await
            }),
        )
        .await;
        history.record_audited(
            &tagged,
            &profile_id,
            RuleVerdict::from(&decision?),
            trace,
            RuleCheckMode::AdmissionInspect,
        );
        let reopened = AgentApprovalStore::new(dir.path().into());
        let old = SafetyHistoryArgs {
            check: Some(initial.check_id),
            ..Default::default()
        }
        .list(&reopened)?;
        assert_eq!(old, vec![initial.clone()]);
        assert_eq!(history.snapshots()?.len(), 2);
        for path in ["rule-history.ndjson", "rule-policy-snapshots.ndjson"] {
            let text = fs::read_to_string(dir.path().join(path))?;
            assert!(!text.contains("synthetic-rule-secret"));
            assert!(!text.contains("synthetic-deny-secret"));
            assert!(!text.contains("private-input"));
        }
        // An unavailable archive must not silently resolve to a same-ID current rule.
        fs::write(dir.path().join("rule-policy-snapshots.ndjson"), b"")?;
        let missing = SafetyHistoryArgs {
            check: Some(initial.check_id),
            ..Default::default()
        }
        .list(&reopened)?;
        let missing = missing[0].audit.as_ref().unwrap();
        assert_eq!(missing.snapshot_id, witness.snapshot_id);
        assert!(missing.snapshot.is_none());
        Ok(())
    }

    #[test]
    fn policy_snapshot_retention_is_bounded_and_content_addressed() -> Result<()> {
        use crate::RulePolicySnapshot;
        let dir = tempfile::tempdir()?;
        let store = AgentApprovalStore::new(dir.path().into());
        let history = store.history();
        let mut snapshot = RulePolicySnapshot {
            schema: 1,
            engine_version: "synthetic".into(),
            profile: CommandProfileId::base(),
            linked_registry_sha256: None,
            ordered_rules: vec![],
        };
        history.retain_snapshot(&snapshot)?;
        let first_id = snapshot.id()?;
        history.retain_snapshot(&snapshot)?;
        assert_eq!(history.snapshots()?.len(), 1);
        for revision in 1..=RuleHistory::LIMIT {
            snapshot.engine_version = format!("synthetic-{revision}");
            history.retain_snapshot(&snapshot)?;
        }
        let retained = history.snapshots()?;
        assert_eq!(retained.len(), RuleHistory::LIMIT);
        assert!(
            retained
                .iter()
                .all(|snapshot| snapshot.id().unwrap() != first_id)
        );
        assert_eq!(retained.last(), Some(&snapshot));
        assert!(
            dir.path()
                .join("rule-policy-snapshots.ndjson")
                .metadata()?
                .len()
                <= RuleHistory::MAX_BYTES
        );
        Ok(())
    }

    #[test]
    fn older_history_links_survive_reopening_and_removing_earlier_records() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = AgentApprovalStore::new(dir.path().into());
        let history = store.history();
        let entry = RuleHistoryEntry::from_request(
            &AuthorizationDecisionRequest::execution(request(
                NotebookId::new(),
                NotebookCellId::new(),
            )?),
            &CommandProfileId::base(),
            RuleVerdict::Ask,
            vec![],
        )
        .unwrap();
        history.append(&entry)?;
        let path = dir.path().join("rule-history.ndjson");
        let mut old: facet_value::Value = facet_json::from_str(&facet_json::to_string(&entry)?)?;
        old.as_object_mut().unwrap().remove("check_id").unwrap();
        let old_line = format!("{}\n", facet_json::to_string(&old)?);
        // A reader may encounter a mixed log after an upgrade. Opening
        // an old record must not change its bytes or use its file offset.
        let mixed = format!("{}{old_line}", fs::read_to_string(&path)?);
        fs::write(&path, &mixed)?;
        let saved = history.recent(None)?.remove(0);
        assert_ne!(saved.check_id, RuleCheckId::legacy());
        assert_ne!(saved.check_id, entry.check_id);
        assert_eq!(fs::read_to_string(&path)?, mixed);
        fs::write(&path, old_line)?;
        let reopened = AgentApprovalStore::new(dir.path().into());
        let link = SafetyHistoryArgs {
            check: Some(saved.check_id),
            ..Default::default()
        };
        assert_eq!(link.list(&reopened)?, vec![saved]);
        Ok(())
    }

    #[test]
    fn cross_chat_history_requires_the_existing_inventory_exception() -> Result<()> {
        use crate::AgentChatThreadId;
        use crate::ShellRuleEngine;
        use crate::ShellRuleExpression;
        let dir = tempfile::tempdir()?;
        let store = AgentApprovalStore::new(dir.path().into());
        let chat = AgentChatThreadId::new();
        let request = "safety history"
            .parse::<CloudTerrastodonShellExpression>()?
            .single_stage()?
            .to_decision_request(
                ExecutionOrigin::Agent,
                OperationAuthorizationScopeContext::default()
                    .with_thread_id(chat.to_string())
                    .with_surface(ExpressionSurface::AgentChat),
            );
        store.enable_shell_rules(vec!["permit".parse()?])?;
        assert!(ShellRuleEngine::check_chat_scope(&request, Some(&store), None).is_err());
        let rows = store.history().recent(None)?;
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].chat, Some(chat));
        assert_eq!(rows[0].decision, RuleVerdict::Deny);
        assert!(
            rows[0]
                .contributions
                .iter()
                .any(|rule| rule.id.as_str() == ShellRuleExpression::CHAT_SCOPE_ID)
        );
        store.enable_shell_rules(vec!["permit --chat-access".parse()?])?;
        ShellRuleEngine::check_chat_scope(&request, Some(&store), None)?;
        Ok(())
    }

    #[test]
    fn rotation_and_interrupted_appends_preserve_the_most_recent_complete_records() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = AgentApprovalStore::new(dir.path().into());
        let history = store.history();
        let request = request(NotebookId::new(), NotebookCellId::new())?;
        let mut row = RuleHistoryEntry::from_request(
            &AuthorizationDecisionRequest::execution(request),
            &CommandProfileId::base(),
            RuleVerdict::Ask,
            vec![],
        )
        .unwrap();
        row.argument_shapes.push("synthetic_type".repeat(8000));
        let path = dir.path().join("rule-history.ndjson");
        for index in 1..=30 {
            row.attempt_id = Some(Uuid::new_v4());
            row.checked_at = Timestamp::from_second(index)?;
            history.append(&row)?;
        }
        assert!(path.metadata()?.len() < RuleHistory::MAX_BYTES);
        let mut file = OpenOptions::new().append(true).open(&path)?;
        file.write_all(&[0xc3])?;
        drop(file);
        assert_eq!(history.recent(None)?[0], row);
        row.attempt_id = Some(Uuid::new_v4());
        row.checked_at = Timestamp::from_second(31)?;
        history.append(&row)?;
        let saved = history.recent(None)?;
        assert_eq!(saved[0], row);
        assert_eq!(saved[1].checked_at, Timestamp::from_second(30)?);
        assert!(saved.len() < 31);
        Ok(())
    }
}
