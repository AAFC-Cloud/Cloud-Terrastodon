use crate::CallerPrincipal;
use crate::ExecutionFuture;
use crate::ExecutionOrigin;
use crate::OperationAuthorizationAskDetails;
use crate::OperationAuthorizationDecision;
use crate::OperationAuthorizationDecisionLogEntry;
use crate::OperationAuthorizationDecisionRequest;
use crate::OperationAuthorizationDecisionResponse;
use crate::OperationAuthorizationPermitDetails;
use crate::OperationAuthorizationPolicy;
use crate::OperationAuthorizationScopeContext;
use crate::OperationAuthorizationStalePermit;
use crate::PipelineInputMatch;
use crate::ResourceCapabilityGrant;
use crate::operation_authorization_decision_log_state::OperationAuthorizationDecisionLogState;
use crate::validate_review_authority;
use eyre::Context;
use eyre::Result;
use eyre::eyre;
use jiff::Timestamp;
use std::fs;
use std::fs::File;
use std::fs::OpenOptions;
use std::io::BufRead;
use std::io::BufReader;
use std::io::Seek;
use std::io::SeekFrom;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::MutexGuard;
use teamy_cancellation::CancellationScope;
use uuid::Uuid;

// A notebook and its chat may consult the same log for one dispatch.
// Every policy still runs and checks denial, scope, expiry and coverage.
// The budget is charged just once per shared log and permit. Each nested
// dispatch gets a fresh scope, even on the same task.
tokio::task_local! {
    static CHARGED: (usize, std::cell::RefCell<Vec<(Arc<Mutex<OperationAuthorizationDecisionLogState>>, Uuid)>>);
}

pub(crate) async fn admission_scope<T>(
    request: &OperationAuthorizationDecisionRequest,
    work: impl Future<Output = T>,
) -> T {
    CHARGED
        .scope(
            (std::ptr::from_ref(request).addr(), Default::default()),
            work,
        )
        .await
}

tokio::task_local! {
    static PENDING: (usize,std::cell::RefCell<Vec<(OperationAuthorizationDecisionLog,Vec<Uuid>,bool)>>);
}

/// Keep the evaluation phase free of writes even for policies wrapping a log.
/// No file or state lock crosses an await. Recheck each selected grant under
/// its writer lock before charging, since another dispatcher may have won.
pub(crate) async fn admit_stack(
    request: &OperationAuthorizationDecisionRequest,
    work: impl Future<Output = Result<(), crate::InvocationDenied>>,
) -> Result<(), crate::InvocationDenied> {
    admission_scope(request, async {
        let pending = PENDING
            .scope(
                (std::ptr::from_ref(request).addr(), Default::default()),
                async {
                    work.await?;
                    Ok::<_, crate::InvocationDenied>(PENDING.with(|(_, uses)| uses.take()))
                },
            )
            .await?;
        OperationAuthorizationDecisionLog::spend_stack(request, &pending).map_err(|error| {
            crate::InvocationDenied::new(format!("Permit charge failed: {error:#}"))
        })
    })
    .await
}

/// Event-sourced, append-only authorization decision log with in-memory indexes
/// and optional NDJSON persistence for [`crate::OperationAuthorizationScope::Global`]
/// and [`crate::OperationAuthorizationScope::Thread`] entries.
#[derive(Debug, Clone)]
pub struct OperationAuthorizationDecisionLog {
    // Private fields keep the in-memory index and optional NDJSON backing file
    // serialized behind a single lock so disk order matches memory state.
    state: Arc<Mutex<OperationAuthorizationDecisionLogState>>,
    path: Option<PathBuf>,
    job: Option<Arc<CancellationScope>>,
}

impl OperationAuthorizationDecisionLog {
    fn spend_stack(
        request: &OperationAuthorizationDecisionRequest,
        pending: &[(Self, Vec<Uuid>, bool)],
    ) -> Result<()> {
        let mut logs = pending.iter().map(|(log, _, _)| log).collect::<Vec<_>>();
        logs.sort_unstable_by_key(|log| Arc::as_ptr(&log.state));
        logs.dedup_by(|a, b| Arc::ptr_eq(&a.state, &b.state));
        let jobs = pending
            .iter()
            .filter_map(|(log, _, _)| log.job.as_ref())
            .collect::<Vec<_>>();
        let mut locked = Vec::new();
        for log in logs {
            let mut state = log.lock_state()?;
            let file = log.reload(&mut state)?;
            locked.push((log, state, file, Vec::new()));
        }
        let now = Timestamp::now();
        for (log, state, _, union) in &mut locked {
            for (other, expected, confirmation) in pending {
                if !Arc::ptr_eq(&log.state, &other.state) {
                    continue;
                }
                let mut selected = Vec::new();
                let decision =
                    log.evaluate_locked(state, request, now, *confirmation, &mut selected)?;
                eyre::ensure!(
                    matches!(decision, OperationAuthorizationDecision::Permit(_))
                        && selected
                            .iter()
                            .map(|p| p.permit_id)
                            .eq(expected.iter().copied()),
                    "Grant changed during admission"
                );
                union.extend(selected);
            }
        }
        // Keep all guards through publication so no dispatcher observes a partial spend.
        for (log, state, file, selected) in &mut locked {
            log.charge(
                request,
                now,
                state,
                file.as_mut(),
                std::mem::take(selected),
                &jobs,
            )?;
        }
        Ok(())
    }

    /// Share transient grants and their usage counters across reviews in this
    /// process. Each open also incorporates decisions appended by other hosts.
    /// Plain open remains an independent view of just the persistent entries.
    pub fn open_shared(path: PathBuf) -> Result<Self> {
        use std::collections::HashMap;
        use std::sync::LazyLock;
        use std::sync::Weak;
        static SESSIONS: LazyLock<
            Mutex<HashMap<PathBuf, Weak<Mutex<OperationAuthorizationDecisionLogState>>>>,
        > = LazyLock::new(Default::default);
        let path = std::path::absolute(path)?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let key = if path.try_exists()? {
            path.canonicalize()?
        } else {
            path.parent()
                .ok_or_else(|| eyre!("Missing log directory"))?
                .canonicalize()?
                .join(
                    path.file_name()
                        .ok_or_else(|| eyre!("Missing log filename"))?,
                )
        };
        #[cfg(windows)]
        let key = PathBuf::from(
            key.to_str()
                .ok_or_else(|| eyre!("Non-Unicode log path"))?
                .to_lowercase(),
        );
        let sessions = || {
            SESSIONS
                .lock()
                .map_err(|error| eyre!("Decision log sessions unavailable: {error}"))
        };
        let existing = sessions()?.get(&key).and_then(Weak::upgrade);
        let state = if let Some(state) = existing {
            state
        } else {
            let fresh = Self::open(path.clone())?;
            let mut logs = sessions()?;
            logs.retain(|_, state| state.strong_count() > 0);
            if let Some(state) = logs.get(&key).and_then(Weak::upgrade) {
                state
            } else {
                logs.insert(key, Arc::downgrade(&fresh.state));
                return Ok(fresh);
            }
        };
        let log = Self {
            state,
            path: Some(path),
            job: None,
        };
        log.reload(&mut *log.lock_state()?)?;
        Ok(log)
    }

    /// Construct an empty, memory-only decision log.
    pub fn in_memory() -> Self {
        Self {
            state: Arc::new(Mutex::new(OperationAuthorizationDecisionLogState::default())),
            path: None,
            job: None,
        }
    }

    /// Open a decision log backed by an NDJSON file at `path`.
    ///
    /// Recover an unterminated tail. Corrupt committed records fail closed.
    pub fn open(path: PathBuf) -> Result<Self> {
        let log = Self {
            path: Some(path),
            ..Self::in_memory()
        };
        log.reload(&mut *log.lock_state()?)?;
        Ok(log)
    }

    // Always acquire the process mutex first. The returned handle owns the
    // exclusive file lock through evaluation, append and index publication.
    fn reload(&self, state: &mut OperationAuthorizationDecisionLogState) -> Result<Option<File>> {
        let Some(path) = &self.path else {
            return Ok(None);
        };
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(path)
            .wrap_err_with(|| format!("opening decision log {}", path.display()))?;
        file.lock()?;
        eyre::ensure!(
            file.metadata()?.len() >= state.disk_offset,
            "Authorization history truncated"
        );
        file.seek(SeekFrom::Start(state.disk_offset))?;
        let mut reader = BufReader::new(&file);
        let mut line = Vec::new();
        while reader.read_until(b'\n', &mut line)? != 0 {
            if !line.ends_with(b"\n") {
                file.set_len(state.disk_offset)?;
                file.sync_data()?;
                break;
            }
            let trimmed = std::str::from_utf8(&line)?.trim();
            if !trimmed.is_empty() {
                let entry = facet_json::from_str(trimmed).wrap_err_with(|| {
                    format!("parsing {} at offset {}", path.display(), state.disk_offset)
                })?;
                state.apply_entry(Self::normalize_loaded_entry(entry));
            }
            state.disk_offset += line.len() as u64;
            line.clear();
        }
        file.seek(SeekFrom::Start(state.disk_offset))?;
        Ok(Some(file))
    }

    /// Attach the cancellation scope of one job to its policy. The index only
    /// keeps weak references, so completed work cannot be kept alive by grants.
    pub fn for_job(&self, scope: &CancellationScope) -> Self {
        Self {
            job: Some(Arc::new(scope.clone())),
            ..self.clone()
        }
    }

    /// Record an unreviewed grant with protected inputs. This cannot confirm a prompt.
    pub fn record_decision_for_request(
        &self,
        request: &OperationAuthorizationDecisionRequest,
        response: OperationAuthorizationDecisionResponse,
    ) -> Result<()> {
        let mut response = response;
        if let OperationAuthorizationDecisionResponse::Permit(p) = &mut response {
            p.granted_by = None;
            p.review_tx_id = None;
        }
        self.record_decision(Self::protect_inputs(request, response)?)
    }
    /// The host authenticates the reviewer and supplies its current delegatable authority.
    pub fn record_reviewed_decision(
        &self,
        request: &OperationAuthorizationDecisionRequest,
        response: OperationAuthorizationDecisionResponse,
        reviewer: &CallerPrincipal,
        authority: &[ResourceCapabilityGrant],
    ) -> Result<()> {
        eyre::ensure!(
            matches!(reviewer, CallerPrincipal::Human),
            "Supervisor reviews require authenticated scope"
        );
        self.record_decision(Self::prepare_response(
            request, response, reviewer, authority,
        )?)
    }

    /// Validate the entire review before acquiring the writer lock. A torn
    /// final line cannot publish only some of its grants. Transient notebook
    /// answers remain in memory even in a mixed review.
    pub fn record_review_batch(
        &self,
        transaction_id: Uuid,
        reviewer: &CallerPrincipal,
        records: impl IntoIterator<
            Item = (
                OperationAuthorizationDecisionRequest,
                OperationAuthorizationDecisionResponse,
                Vec<ResourceCapabilityGrant>,
            ),
        >,
    ) -> Result<()> {
        self.record_review_with_scope(transaction_id, reviewer, records, None)
    }
    /// Validate and debit the authenticated supervisor under the same lock as the review.
    pub fn record_review_with_scope(
        &self,
        transaction_id: Uuid,
        reviewer: &CallerPrincipal,
        records: impl IntoIterator<
            Item = (
                OperationAuthorizationDecisionRequest,
                OperationAuthorizationDecisionResponse,
                Vec<ResourceCapabilityGrant>,
            ),
        >,
        reviewer_scope: Option<&OperationAuthorizationScopeContext>,
    ) -> Result<()> {
        let records = records.into_iter().collect::<Vec<_>>();
        let mut state = self.lock_state()?;
        let file = self.reload(&mut state)?;
        if state.review_batch_transactions.contains(&transaction_id) {
            return Ok(());
        }
        let mut parent_uses = vec![];
        let now = Timestamp::now();
        let responses = records
            .into_iter()
            .map(|(request, mut response, mut authority)| {
                if !matches!(reviewer, CallerPrincipal::Human)
                    && let OperationAuthorizationDecisionResponse::Permit(child) = &mut response
                {
                    eyre::ensure!(
                        child.matches_identity(&request)
                            && Some(&child.approved_subspace_snapshot)
                                == request.subspace_snapshot.as_ref()
                            && child.scope
                                == crate::OperationAuthorizationScope::one_call(&request)?
                            && child.max_uses == Some(1)
                            && matches!(
                                child.argument_match,
                                crate::OperationAuthorizationArgumentMatch::StructurallyEquivalent(
                                    _
                                )
                            ),
                        "Delegation requires an exact single call"
                    );
                    child.delegatable = false;
                    for grant in &mut child.resource_grants {
                        grant.delegatable = false;
                    }
                    let mut parent_request = request.clone();
                    parent_request.origin = reviewer.origin();
                    parent_request.caller = Some(reviewer.clone());
                    parent_request.scope_context = reviewer_scope
                        .ok_or_else(|| eyre!("Missing supervisor scope"))?
                        .clone();
                    parent_request.parent_permit = None;
                    let mut selected = Vec::new();
                    let decision =
                        self.evaluate_locked(&state, &parent_request, now, false, &mut selected)?;
                    eyre::ensure!(
                        matches!(decision, OperationAuthorizationDecision::Permit(_))
                            && !selected.is_empty(),
                        "Missing active supervisor permit"
                    );
                    authority.clear();
                    for parent in selected {
                        eyre::ensure!(parent.delegatable, "Operation is not delegatable");
                        let used = state
                            .permit_uses
                            .get(&parent.permit_id)
                            .copied()
                            .unwrap_or_default();
                        let pending = parent_uses
                            .iter()
                            .filter(|id| **id == parent.permit_id)
                            .count() as u64;
                        eyre::ensure!(
                            parent
                                .max_uses
                                .is_none_or(|limit| used.saturating_add(pending) < limit),
                            "Delegation exceeds use limit"
                        );
                        parent_uses.push(parent.permit_id);
                        authority.extend(parent.resource_grants.iter().cloned());
                        child.execution_timeout = parent
                            .execution_timeout
                            .into_iter()
                            .chain(child.execution_timeout)
                            .min();
                        if let Some(end) = parent.expires_at()? {
                            child.granted_at = now;
                            if child.expires_at()?.is_none_or(|expiry| expiry > end) {
                                child.grant_timespan = Some(child.granted_at.until(end)?);
                            }
                        }
                    }
                }
                Self::prepare_response(&request, response, reviewer, &authority)
            })
            .collect::<Result<Vec<_>>>()?;
        if responses.is_empty() {
            return Ok(());
        }
        let denied = responses
            .iter()
            .any(|r| matches!(r, OperationAuthorizationDecisionResponse::Deny(_)));
        let (durable, transient): (Vec<_>, Vec<_>) = responses
            .into_iter()
            .filter(|r| !denied || matches!(r, OperationAuthorizationDecisionResponse::Deny(_)))
            .partition(|r| {
                r.is_persistent() || matches!(r, OperationAuthorizationDecisionResponse::Deny(_))
            });
        if denied {
            parent_uses.clear();
        }
        // A pre-batch host may already have published an individual stage
        // before the chat journal append was interrupted.
        let durable = durable
            .into_iter()
            .filter(|response| {
                !matches!(response,
            OperationAuthorizationDecisionResponse::Permit(p)
                if p.review_tx_id.is_some_and(|id| state.review_transactions.contains(&id)))
            })
            .collect::<Vec<_>>();
        if durable.is_empty() && transient.is_empty() {
            return Ok(());
        }
        let persist = !durable.is_empty() || !parent_uses.is_empty();
        Self::append_entry_locked(
            file,
            &mut state,
            OperationAuthorizationDecisionLogEntry::ReviewSubmitted {
                transaction_id,
                parent_uses,
                responses: durable,
            },
            persist,
        )?;
        for grant in transient {
            state.apply_entry(OperationAuthorizationDecisionLogEntry::DecisionRecorded(
                grant,
            ));
        }
        Ok(())
    }

    fn prepare_response(
        request: &OperationAuthorizationDecisionRequest,
        mut response: OperationAuthorizationDecisionResponse,
        reviewer: &CallerPrincipal,
        authority: &[ResourceCapabilityGrant],
    ) -> Result<OperationAuthorizationDecisionResponse> {
        eyre::ensure!(
            response.operation() == request.operation,
            "Review targets another operation"
        );
        if let OperationAuthorizationDecisionResponse::Permit(permit) = &mut response {
            validate_review_authority(
                reviewer,
                &request.effective_caller(),
                &permit.resource_grants,
                authority,
            )
            .map_err(eyre::Report::msg)?;
            permit.granted_by = Some(reviewer.clone());
        }
        Self::protect_inputs(request, response)
    }
    fn protect_inputs(
        request: &OperationAuthorizationDecisionRequest,
        mut response: OperationAuthorizationDecisionResponse,
    ) -> Result<OperationAuthorizationDecisionResponse> {
        if let OperationAuthorizationDecisionResponse::Permit(permit) = &mut response {
            permit.argument_match = permit.argument_match.redacted_for_request(request)?;
            if let Some(input) = &request.pipeline_input
                && input.provenance.has_hidden_content()
            {
                eyre::ensure!(
                    permit
                        .pipeline_match
                        .as_ref()
                        .is_none_or(|m| m.matches(Some(input))),
                    "Pipeline differs from reviewed input"
                );
                if permit.pipeline_match.is_none() {
                    let audit = input.redacted_for_audit();
                    let pinned = if let Some(value_digest) = audit.value_digest {
                        PipelineInputMatch::ExactValueDigest {
                            shape: audit.shape,
                            value_digest,
                        }
                    } else if let Some(resource) = audit.resource {
                        PipelineInputMatch::ResourceIdentity {
                            kind: resource.kind,
                            id: resource.id,
                        }
                    } else {
                        eyre::bail!("Missing hidden pipeline digest or resource identity");
                    };
                    permit.pipeline_match = Some(pinned);
                }
            }
        }
        Ok(response)
    }
    /// Remember the rejected invocation for this session without turning a
    /// single response into a denial for its entire operation and scope.
    pub fn record_denied_call(
        &self,
        details: crate::OperationAuthorizationDenyDetails,
    ) -> Result<()> {
        let mut state = self.lock_state()?;
        let file = self.reload(&mut state)?;
        Self::append_entry_locked(
            file,
            &mut state,
            OperationAuthorizationDecisionLogEntry::CallDenied(details),
            false,
        )
    }

    /// For legacy decisions without protected inputs. Use record_review_batch for reviews.
    pub fn record_decision(&self, response: OperationAuthorizationDecisionResponse) -> Result<()> {
        let persist = response.is_persistent();
        let mut state = self.lock_state()?;
        let file = self.reload(&mut state)?;
        if let OperationAuthorizationDecisionResponse::Permit(p) = &response
            && let Some(tx) = p.review_tx_id
            && state.review_transactions.contains(&tx)
        {
            return Ok(());
        }
        Self::append_entry_locked(
            file,
            &mut state,
            OperationAuthorizationDecisionLogEntry::DecisionRecorded(response),
            persist,
        )
    }

    /// Record one execution use of `permit_id` and return its updated usage count.
    ///
    /// Persists the usage event when a backing file is configured and the
    /// referenced permit has a persistent scope.
    pub fn record_use(
        &self,
        permit_id: Uuid,
        operation: impl Into<String>,
        used_at: Timestamp,
    ) -> Result<u64> {
        let mut state = self.lock_state()?;
        let file = self.reload(&mut state)?;
        let persist = state.is_permit_persistent(permit_id);
        Self::append_entry_locked(
            file,
            &mut state,
            OperationAuthorizationDecisionLogEntry::PermitUsed {
                permit_id,
                used_at,
                operation: operation.into(),
            },
            persist,
        )?;
        Ok(state.permit_uses.get(&permit_id).copied().unwrap_or(0))
    }

    /// Revoke `permit_id` so it can no longer authorize subsequent requests.
    ///
    /// Persists the revocation event when a backing file is configured and the
    /// referenced permit has a persistent scope.
    pub fn revoke_permit(
        &self,
        permit_id: Uuid,
        revoked_at: Timestamp,
        reason: Option<String>,
    ) -> Result<()> {
        self.revoke_with_cancellation(permit_id, revoked_at, reason, false)
    }

    /// Optionally cancel jobs admitted by this permit. Revocation and the
    /// capture of affected jobs share the dispatch lock. Signal afterwards so
    /// callbacks cannot deadlock against this log.
    pub fn revoke_with_cancellation(
        &self,
        permit_id: Uuid,
        revoked_at: Timestamp,
        reason: Option<String>,
        cancel_jobs: bool,
    ) -> Result<()> {
        let mut state = self.lock_state()?;
        let file = self.reload(&mut state)?;
        let persist = state.is_permit_persistent(permit_id);
        Self::append_entry_locked(
            file,
            &mut state,
            OperationAuthorizationDecisionLogEntry::PermitRevoked {
                permit_id,
                revoked_at,
                reason,
            },
            persist,
        )?;
        if cancel_jobs {
            let jobs = state.running.remove(&permit_id).unwrap_or_default();
            drop(state);
            for scope in jobs.into_iter().filter_map(|job| job.upgrade()) {
                scope.request_cancel(format!("Permission {permit_id} revoked"));
            }
        }
        Ok(())
    }

    /// Return a monotonically advancing revision for the append-only log.
    ///
    /// Every recorded decision, permit use, or revocation appends an entry, so
    /// callers can cheaply detect whether cached views derived from this log are
    /// stale. Returns `0` if the log lock is poisoned.
    pub fn revision(&self) -> u64 {
        let mut state = self.state.lock().unwrap_or_else(|error| {
            tracing::warn!(%error, "Recovering decision log revision");
            error.into_inner()
        });
        if let Err(error) = self.reload(&mut state) {
            tracing::warn!(%error, "Returning last known decision log revision");
        }
        state.revision
    }

    /// Return the earliest expiration instant among active permits that apply to
    /// `notebook_id` at `now`, if any timed permit is active.
    ///
    /// Cached Notebook permission views can use this to refresh automatically
    /// when a timed permit expires instead of waiting for another log entry.
    pub fn earliest_active_expiry_for_notebook(
        &self,
        notebook_id: &str,
        now: Timestamp,
    ) -> Result<Option<Timestamp>> {
        let mut earliest: Option<Timestamp> = None;
        for (decision, _) in self.active_decisions_for_notebook(notebook_id, now)? {
            if let OperationAuthorizationDecisionResponse::Permit(permit) = decision
                && let Some(expiry) = permit.expires_at()?
            {
                earliest = Some(earliest.map_or(expiry, |current| current.min(expiry)));
            }
        }
        Ok(earliest)
    }

    /// Return the total recorded usage count for `permit_id`.
    pub fn usage_count(&self, permit_id: Uuid) -> Result<u64> {
        let mut state = self.lock_state()?;
        self.reload(&mut state)?;
        Ok(state.permit_uses.get(&permit_id).copied().unwrap_or(0))
    }

    /// Return all recorded decisions for `operation` in chronological order.
    pub fn history_for_operation(
        &self,
        operation: &str,
    ) -> Result<Vec<OperationAuthorizationDecisionResponse>> {
        let mut state = self.lock_state()?;
        self.reload(&mut state)?;
        Ok(state
            .decisions_by_operation
            .get(operation)
            .cloned()
            .unwrap_or_default())
    }

    /// Return the most recent `granted_at` timestamp among permits matching
    /// `request`, including expired, exhausted, revoked, or drifted permits.
    pub fn last_granted_at(
        &self,
        request: &OperationAuthorizationDecisionRequest,
    ) -> Result<Option<Timestamp>> {
        let mut state = self.lock_state()?;
        self.reload(&mut state)?;
        Ok(Self::last_granted_at_locked(&state, request))
    }

    /// Inspect `request` against recorded decisions at instant `now` without
    /// consuming a permit use.
    ///
    /// Suitable for approval review previews, historical context lookups, and
    /// drift banners before an operation executes.
    pub fn inspect_at(
        &self,
        request: &OperationAuthorizationDecisionRequest,
        now: Timestamp,
    ) -> Result<OperationAuthorizationDecision> {
        self.resolve_at(request, now, false, false)
    }

    /// Return all active (unrevoked, unexpired, non-exhausted) permits whose
    /// scope matches `scope_context` at instant `now`, newest first, paired
    /// with each permit's recorded usage count.
    pub fn active_permits_for_scope(
        &self,
        scope_context: &OperationAuthorizationScopeContext,
        now: Timestamp,
    ) -> Result<Vec<(OperationAuthorizationPermitDetails, u64)>> {
        self.active_permits_filtered(None, scope_context, now)
    }

    /// Return all active permits whose scope and principal match `origin` and
    /// `scope_context` at instant `now`, newest first.
    pub fn active_permits_for_origin_and_scope(
        &self,
        origin: ExecutionOrigin,
        scope_context: &OperationAuthorizationScopeContext,
        now: Timestamp,
    ) -> Result<Vec<(OperationAuthorizationPermitDetails, u64)>> {
        self.active_permits_filtered(Some(origin), scope_context, now)
    }

    /// Return all active permits and denials relevant to `notebook_id` across
    /// both principals (Global, AllNotebooks, and This Notebook) at instant `now`,
    /// newest first, paired with usage counts (0 for denials).
    pub fn active_decisions_for_notebook(
        &self,
        notebook_id: &str,
        now: Timestamp,
    ) -> Result<Vec<(OperationAuthorizationDecisionResponse, u64)>> {
        let scope_context = OperationAuthorizationScopeContext::default()
            .with_notebook_id(notebook_id)
            .with_thread_id(notebook_id);
        let mut state = self.lock_state()?;
        let _file = self.reload(&mut state)?;
        let mut active = Vec::new();
        for entry in state.entries.iter().rev() {
            let OperationAuthorizationDecisionLogEntry::DecisionRecorded(response) = entry else {
                continue;
            };
            match response {
                OperationAuthorizationDecisionResponse::Permit(permit) => {
                    if !permit.scope.visible_in_notebook(&scope_context) {
                        continue;
                    }
                    // The permit may still be recorded after a job completes,
                    // but its run ID cannot match any subsequent play.
                    if matches!(
                        permit.scope,
                        crate::OperationAuthorizationScope::CellRun { .. }
                    ) && state
                        .running
                        .get(&permit.permit_id)
                        .is_some_and(|jobs| jobs.iter().all(|job| job.strong_count() == 0))
                    {
                        continue;
                    }
                    if state.revoked_permits.contains(&permit.permit_id) {
                        continue;
                    }
                    if permit.is_expired_at(now)? {
                        continue;
                    }
                    let uses = state
                        .permit_uses
                        .get(&permit.permit_id)
                        .copied()
                        .unwrap_or(0);
                    if permit.max_uses.is_some_and(|limit| uses >= limit) {
                        continue;
                    }
                    active.push((response.clone(), uses));
                }
                OperationAuthorizationDecisionResponse::Deny(deny) => {
                    if !deny.scope.visible_in_notebook(&scope_context) {
                        continue;
                    }
                    active.push((response.clone(), 0));
                }
            }
        }
        Ok(active)
    }

    /// Include jobs already admitted by an expired, revoked or exhausted
    /// permission. They can still be cancelled from the permissions blade.
    pub fn running_permits_for_notebook(
        &self,
        notebook_id: &str,
    ) -> Result<Vec<OperationAuthorizationPermitDetails>> {
        let scope = OperationAuthorizationScopeContext::default()
            .with_notebook_id(notebook_id)
            .with_thread_id(notebook_id);
        let state = self.lock_state()?;
        let mut permits = state
            .running
            .iter()
            .filter(|(_, jobs)| jobs.iter().any(|job| job.strong_count() > 0))
            .filter_map(|(id, _)| state.permits_by_id.get(id))
            .filter(|permit| permit.scope.visible_in_notebook(&scope))
            .cloned()
            .collect::<Vec<_>>();
        permits.sort_by_key(|permit| permit.granted_at);
        Ok(permits)
    }

    fn active_permits_filtered(
        &self,
        origin: Option<ExecutionOrigin>,
        scope_context: &OperationAuthorizationScopeContext,
        now: Timestamp,
    ) -> Result<Vec<(OperationAuthorizationPermitDetails, u64)>> {
        let mut state = self.lock_state()?;
        let _file = self.reload(&mut state)?;
        let mut active = Vec::new();
        for entry in state.entries.iter().rev() {
            let OperationAuthorizationDecisionLogEntry::DecisionRecorded(
                OperationAuthorizationDecisionResponse::Permit(permit),
            ) = entry
            else {
                continue;
            };
            let scope_matches = match origin {
                Some(origin) => permit.scope.matches_for_origin(origin, scope_context),
                None => permit.scope.matches(scope_context),
            };
            if !scope_matches {
                continue;
            }
            if state.revoked_permits.contains(&permit.permit_id) {
                continue;
            }
            if permit.is_expired_at(now)? {
                continue;
            }
            let uses = state
                .permit_uses
                .get(&permit.permit_id)
                .copied()
                .unwrap_or(0);
            if permit.max_uses.is_some_and(|limit| uses >= limit) {
                continue;
            }
            active.push(((**permit).clone(), uses));
        }
        Ok(active)
    }

    fn normalize_loaded_entry(
        mut entry: OperationAuthorizationDecisionLogEntry,
    ) -> OperationAuthorizationDecisionLogEntry {
        let responses = match &mut entry {
            OperationAuthorizationDecisionLogEntry::DecisionRecorded(response) => {
                std::slice::from_mut(response)
            }
            OperationAuthorizationDecisionLogEntry::ReviewSubmitted { responses, .. } => {
                responses.as_mut_slice()
            }
            _ => return entry,
        };
        for response in responses {
            let scope = match response {
                OperationAuthorizationDecisionResponse::Permit(p) => &mut p.scope,
                OperationAuthorizationDecisionResponse::Deny(d) => &mut d.scope,
            };
            *scope = scope.clone().normalize_legacy();
        }
        entry
    }

    /// Evaluate `request` against recorded decisions at instant `now`.
    ///
    /// Explicit denials matching scope take precedence over permits and parent
    /// permits. Nested child calls carrying `parent_permit` abstain when no
    /// denial matches. Matching active permits must prove transitive subspace
    /// coverage against `request.subspace_snapshot`; on approval, one usage is
    /// atomically recorded before returning [`OperationAuthorizationDecision::Permit`].
    pub fn evaluate_at(
        &self,
        request: &OperationAuthorizationDecisionRequest,
        now: Timestamp,
    ) -> Result<OperationAuthorizationDecision> {
        self.resolve_at(request, now, true, false)
    }

    /// Always-ask profiles can use a fresh single-call confirmation issued
    /// for this manual play. Existing saved grants still cannot bypass review.
    pub fn cell_confirmation_at(
        &self,
        request: &OperationAuthorizationDecisionRequest,
        now: Timestamp,
        consume: bool,
    ) -> Result<OperationAuthorizationDecision> {
        self.resolve_at(request, now, consume, true)
    }

    fn resolve_at(
        &self,
        request: &OperationAuthorizationDecisionRequest,
        now: Timestamp,
        consume: bool,
        confirmation_only: bool,
    ) -> Result<OperationAuthorizationDecision> {
        let mut state = self.lock_state()?;
        let mut file = self.reload(&mut state)?;
        let mut selected = Vec::new();
        let decision =
            self.evaluate_locked(&state, request, now, confirmation_only, &mut selected)?;
        let ids = selected.iter().map(|p| p.permit_id).collect::<Vec<_>>();
        if !consume {
            return Ok(decision);
        }
        if matches!(decision, OperationAuthorizationDecision::Permit(_)) {
            if PENDING
                .try_with(|(key, uses)| {
                    if *key != std::ptr::from_ref(request).addr() {
                        return false;
                    }
                    uses.borrow_mut()
                        .push((self.clone(), ids, confirmation_only));
                    true
                })
                .unwrap_or(false)
            {
                return Ok(decision);
            }
            self.charge(
                request,
                now,
                &mut state,
                file.as_mut(),
                selected,
                &self.job.iter().collect::<Vec<_>>(),
            )?;
        }
        Ok(decision)
    }

    fn charge(
        &self,
        request: &OperationAuthorizationDecisionRequest,
        now: Timestamp,
        state: &mut OperationAuthorizationDecisionLogState,
        file: Option<&mut File>,
        mut selected: Vec<OperationAuthorizationPermitDetails>,
        scopes: &[&Arc<CancellationScope>],
    ) -> Result<()> {
        let mut unique = std::collections::HashSet::new();
        selected.retain(|permit| {
            unique.insert(permit.permit_id) && !self.already_charged(request, permit.permit_id)
        });
        let persistent: Vec<_> = selected
            .iter()
            .filter(|p| p.is_persistent())
            .map(|p| p.permit_id)
            .collect();
        if !persistent.is_empty() {
            let entry = if let [permit_id] = persistent.as_slice() {
                OperationAuthorizationDecisionLogEntry::PermitUsed {
                    permit_id: *permit_id,
                    operation: request.operation.clone(),
                    used_at: now,
                }
            } else {
                OperationAuthorizationDecisionLogEntry::PermitsUsed {
                    permit_ids: persistent,
                    operation: request.operation.clone(),
                    used_at: now,
                }
            };
            if let Some(file) = file {
                Self::write_entry(file, state, &entry)?;
            }
            state.apply_entry(entry);
        }
        for permit in selected {
            if !permit.is_persistent() {
                state.apply_entry(OperationAuthorizationDecisionLogEntry::PermitUsed {
                    permit_id: permit.permit_id,
                    operation: request.operation.clone(),
                    used_at: now,
                });
            }
            let _ = CHARGED.try_with(|(key, charges)| {
                if std::ptr::from_ref(request).addr() != *key {
                    return;
                }
                charges
                    .borrow_mut()
                    .push((self.state.clone(), permit.permit_id));
            });
            for job in scopes {
                let jobs = state.running.entry(permit.permit_id).or_default();
                jobs.retain(|job| job.strong_count() > 0);
                let weak = Arc::downgrade(job);
                if !jobs.iter().any(|active| active.ptr_eq(&weak)) {
                    jobs.push(weak);
                }
            }
        }
        Ok(())
    }

    fn already_charged(&self, request: &OperationAuthorizationDecisionRequest, id: Uuid) -> bool {
        CHARGED
            .try_with(|(key, charges)| {
                std::ptr::from_ref(request).addr() == *key
                    && charges
                        .borrow()
                        .iter()
                        .any(|(log, permit)| Arc::ptr_eq(log, &self.state) && *permit == id)
            })
            .unwrap_or(false)
    }

    fn evaluate_locked(
        &self,
        state: &OperationAuthorizationDecisionLogState,
        request: &OperationAuthorizationDecisionRequest,
        now: Timestamp,
        confirmation_only: bool,
        selected: &mut Vec<OperationAuthorizationPermitDetails>,
    ) -> Result<OperationAuthorizationDecision> {
        if let Some(deny) = request.revoked_denial(now) {
            return Ok(deny);
        }
        if let Some(decisions) = state.decisions_by_operation.get(&request.operation) {
            for decision in decisions.iter().rev() {
                if let OperationAuthorizationDecisionResponse::Deny(deny) = decision
                    && deny
                        .scope
                        .matches_for_caller(&request.effective_caller(), &request.scope_context)
                {
                    return Ok(OperationAuthorizationDecision::Deny(deny.clone()));
                }
            }
        }

        if let Some(parent) = &request.parent_permit {
            eyre::ensure!(
                !state.revoked_permits.contains(&parent.permit_id) && !parent.is_expired_at(now)?,
                "Inactive parent permit {}",
                parent.permit_id
            );
            if request.referenced_resources().next().is_none() {
                return Ok(OperationAuthorizationDecision::Abstain);
            }
        }

        let mut missing = request.unowned_resources().collect::<Vec<_>>();
        let mut stale_permit: Option<OperationAuthorizationStalePermit> = None;
        let mut inactive_reason: Option<String> = None;

        if let Some(decisions) = state.decisions_by_operation.get(&request.operation) {
            for decision in decisions.iter().rev() {
                let OperationAuthorizationDecisionResponse::Permit(permit) = decision else {
                    continue;
                };
                if now < permit.granted_at {
                    continue;
                }
                if confirmation_only
                    && !(permit.max_uses == Some(1)
                        && match permit.scope {
                            crate::OperationAuthorizationScope::Attempt { .. } => {
                                permit.granted_by.is_some()
                            }
                            crate::OperationAuthorizationScope::CellRun { .. } => {
                                request.scope_context.attempt_id.is_none()
                            }
                            _ => false,
                        })
                {
                    continue;
                }
                if !permit.matches_identity(request) {
                    continue;
                }
                if state.revoked_permits.contains(&permit.permit_id) {
                    if inactive_reason.is_none() {
                        inactive_reason = Some(format!(
                            "Previous permit `{}` was revoked",
                            permit.permit_id
                        ));
                    }
                    continue;
                }
                if let Some(expiry) = permit.expires_at()?
                    && now >= expiry
                {
                    if inactive_reason.is_none() {
                        inactive_reason = Some(format!(
                            "Previous permit `{}` expired at {expiry}",
                            permit.permit_id
                        ));
                    }
                    continue;
                }
                let uses = state
                    .permit_uses
                    .get(&permit.permit_id)
                    .copied()
                    .unwrap_or(0);
                if let Some(limit) = permit.max_uses
                    && uses >= limit
                    && !self.already_charged(request, permit.permit_id)
                {
                    if inactive_reason.is_none() {
                        inactive_reason = Some(format!(
                            "Previous permit `{}` reached its maximum of {limit} use(s)",
                            permit.permit_id
                        ));
                    }
                    continue;
                }

                match &request.subspace_snapshot {
                    Some(actual) => match permit.covers_snapshot(actual) {
                        Ok(()) => {
                            let before = missing.len();
                            missing.retain(|r| !permit.resource_grants.iter().any(|g| g.covers(r)));
                            if before == 0 || missing.len() < before {
                                selected.push((**permit).clone())
                            }
                            if missing.is_empty() {
                                break;
                            }
                        }
                        Err(drift) => {
                            if stale_permit.is_none() {
                                stale_permit = Some(OperationAuthorizationStalePermit {
                                    permit_id: permit.permit_id,
                                    granted_at: permit.granted_at,
                                    drift_diagnostic: drift,
                                });
                            }
                        }
                    },
                    None => {
                        if inactive_reason.is_none() {
                            inactive_reason = Some(
                                "Cannot verify permit coverage because no transitive action subspace snapshot was provided"
                                    .to_owned(),
                            );
                        }
                    }
                }
            }
        }

        if let Some(resource) = missing.first() {
            return Ok(OperationAuthorizationDecision::Ask(
                OperationAuthorizationAskDetails {
                    reason: Some(format!(
                        "Missing authorization for {:?} {}",
                        resource.kind, resource.id
                    )),
                    ..Default::default()
                },
            ));
        }
        if let Some(mut granted) = selected.first().cloned() {
            for additional in selected.iter().skip(1) {
                // Every selected permit covers this exact tree. Pin the combined grant to
                // that common subtree so no surplus child from any permit can escape.
                granted.approved_subspace_snapshot = request
                    .subspace_snapshot
                    .clone()
                    .ok_or_else(|| eyre!("Missing common snapshot"))?;
                granted.execution_timeout = granted
                    .execution_timeout
                    .into_iter()
                    .chain(additional.execution_timeout)
                    .min();
                granted.delegatable &= additional.delegatable;
                granted
                    .resource_grants
                    .extend(additional.resource_grants.iter().cloned());
            }
            return Ok(OperationAuthorizationDecision::permit(granted));
        }

        let last_granted_at = Self::last_granted_at_locked(state, request);
        let reason = if stale_permit.is_some() {
            None
        } else {
            inactive_reason
        };

        Ok(OperationAuthorizationDecision::Ask(
            OperationAuthorizationAskDetails {
                reason,
                stale_permit,
                last_granted_at,
                requires_confirmation: false,
            },
        ))
    }

    fn lock_state(&self) -> Result<MutexGuard<'_, OperationAuthorizationDecisionLogState>> {
        self.state.lock().map_err(|error| {
            eyre!("operation authorization decision log lock was poisoned: {error}")
        })
    }

    fn last_granted_at_locked(
        state: &OperationAuthorizationDecisionLogState,
        request: &OperationAuthorizationDecisionRequest,
    ) -> Option<Timestamp> {
        state
            .decisions_by_operation
            .get(&request.operation)?
            .iter()
            .filter_map(|decision| match decision {
                OperationAuthorizationDecisionResponse::Permit(permit)
                    if permit.matches_identity(request) =>
                {
                    Some(permit.granted_at)
                }
                _ => None,
            })
            .max()
    }

    fn append_entry_locked(
        mut file: Option<File>,
        state: &mut OperationAuthorizationDecisionLogState,
        entry: OperationAuthorizationDecisionLogEntry,
        persist: bool,
    ) -> Result<()> {
        if persist && let Some(file) = file.as_mut() {
            Self::write_entry(file, state, &entry)?;
        }
        state.apply_entry(entry);
        Ok(())
    }

    fn write_entry(
        file: &mut File,
        state: &mut OperationAuthorizationDecisionLogState,
        entry: &OperationAuthorizationDecisionLogEntry,
    ) -> Result<()> {
        let mut encoded = facet_json::to_string(entry)?;
        encoded.push('\n');
        file.write_all(encoded.as_bytes())?;
        file.sync_data()?;
        state.disk_offset += encoded.len() as u64;
        Ok(())
    }
}

impl OperationAuthorizationPolicy for OperationAuthorizationDecisionLog {
    fn preview<'a>(
        &'a self,
        request: &'a OperationAuthorizationDecisionRequest,
    ) -> ExecutionFuture<'a, OperationAuthorizationDecision> {
        Box::pin(async move { self.inspect_at(request, Timestamp::now()) })
    }

    fn evaluate<'a>(
        &'a self,
        request: &'a OperationAuthorizationDecisionRequest,
    ) -> ExecutionFuture<'a, OperationAuthorizationDecision> {
        Box::pin(async move { self.evaluate_at(request, Timestamp::now()) })
    }
}

#[cfg(test)]
mod tests {
    use super::OperationAuthorizationDecisionLog;
    use crate::CanonicalOperationArguments;
    use crate::ExecutionOrigin;
    use crate::OperationAuthorizationArgumentMatch;
    use crate::OperationAuthorizationDecision;
    use crate::OperationAuthorizationDecisionLogEntry;
    use crate::OperationAuthorizationDecisionRequest;
    use crate::OperationAuthorizationDecisionResponse;
    use crate::OperationAuthorizationDenyDetails;
    use crate::OperationAuthorizationPermitDetails;
    use crate::OperationAuthorizationPolicy;
    use crate::OperationAuthorizationScope;
    use crate::OperationAuthorizationScopeContext;
    use cloud_terrastodon_registry::Effect;
    use cloud_terrastodon_registry::TransitiveActionSubspaceSnapshot;
    use eyre::Result;
    use facet_value::value;
    use jiff::Span;
    use jiff::Timestamp;
    use jiff::ToSpan;
    use jiff::tz::TimeZone;
    use std::fs;
    use std::time::Duration;
    use tempfile::tempdir;
    use uuid::Uuid;

    #[cfg(windows)]
    #[test]
    fn case_aliases_share_transient_grants() -> Result<()> {
        let dir = tempdir()?;
        let a = OperationAuthorizationDecisionLog::open_shared(dir.path().join("Grants"))?;
        let b = OperationAuthorizationDecisionLog::open_shared(dir.path().join("GRANTS"))?;
        assert!(std::sync::Arc::ptr_eq(&a.state, &b.state));
        Ok(())
    }
    #[test]
    fn attempts_and_notebook_grants_do_not_cross_chats() {
        use crate::CallerPrincipal;
        let mut ctx = OperationAuthorizationScopeContext::default().with_thread_id("B");
        let id = Uuid::new_v4();
        ctx.attempt_id = Some(id);
        let b = CallerPrincipal::AgentChat {
            chat_id: "B".into(),
        };
        assert!(
            !OperationAuthorizationScope::AllNotebooks(ExecutionOrigin::Agent)
                .matches_for_caller(&b, &ctx)
        );
        assert!(
            !OperationAuthorizationScope::Attempt {
                id,
                caller: CallerPrincipal::AgentChat {
                    chat_id: "A".into()
                }
            }
            .matches_for_caller(&b, &ctx)
        );
    }
    #[tokio::test]
    async fn invalid_permits_cannot_mask_denials_or_authorize_agents() -> Result<()> {
        use crate::CloudTerrastodonExecutor;
        use crate::ExecutionFuture;
        use crate::TestAuthenticationProvider;
        use cloud_terrastodon_cache::WorkCache;
        use std::sync::Arc;
        struct Fixed(OperationAuthorizationDecision);
        impl OperationAuthorizationPolicy for Fixed {
            fn preview<'a>(
                &'a self,
                _: &'a OperationAuthorizationDecisionRequest,
            ) -> ExecutionFuture<'a, OperationAuthorizationDecision> {
                Box::pin(async { Ok(self.0.clone()) })
            }
            fn evaluate<'a>(
                &'a self,
                r: &'a OperationAuthorizationDecisionRequest,
            ) -> ExecutionFuture<'a, OperationAuthorizationDecision> {
                self.preview(r)
            }
        }
        teamy_cancellation::CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(TestAuthenticationProvider::offline("lattice")?),
                    scope,
                )
                .with_origin(ExecutionOrigin::Agent);
                let request =
                    sample_request("read", Some(read_snapshot("read")), Default::default());
                let layer = |d| executor.with_authorization_policy(Arc::new(Fixed(d)));
                assert!(
                    layer(OperationAuthorizationDecision::Abstain)
                        .evaluate_authorization_request(&request)
                        .await
                        .is_err()
                );
                let mut p = sample_permit(
                    "other",
                    Timestamp::UNIX_EPOCH,
                    OperationAuthorizationScope::Global,
                    read_snapshot("read"),
                );
                assert!(
                    layer(OperationAuthorizationDecision::permit(p.clone()))
                        .evaluate_authorization_request(&request)
                        .await
                        .is_err()
                );
                p.operation = "read".into();
                p.grant_timespan = Some(1.hour());
                let expired = layer(OperationAuthorizationDecision::permit(p));
                assert!(
                    expired
                        .preview_authorization(&request, false)
                        .await?
                        .is_err()
                );
                let denied = expired.with_authorization_policy(Arc::new(Fixed(
                    request.deny(Timestamp::now(), "veto".into()),
                )));
                assert!(
                    denied
                        .evaluate_authorization_request(&request)
                        .await
                        .unwrap_err()
                        .to_string()
                        .contains("veto")
                );
                eyre::Ok(())
            })
            .await
    }
    #[test]
    fn delegated_resources_are_conjunctive_and_revocation_dominates() -> Result<()> {
        use crate::CallerPrincipal;
        use crate::PipelineInputAuthorization;
        use crate::ResourceCapabilityGrant;
        use crate::ResourceCapabilityRight::Read;
        use crate::ResourceCapabilityRight::Write;
        use crate::ResourceDescriptor;
        use crate::ResourceKind;
        let op = "file";
        let now = base_time()?;
        let log = OperationAuthorizationDecisionLog::in_memory();
        let mut request = sample_request(op, Some(read_snapshot(op)), Default::default());
        let a = CallerPrincipal::AgentChat {
            chat_id: "A".into(),
        };
        let b = CallerPrincipal::AgentChat {
            chat_id: "B".into(),
        };
        request.caller = Some(a.clone());
        let kind = ResourceKind::LiveFileHandle;
        let resource = ResourceDescriptor {
            kind,
            id: "a".into(),
            owner: CallerPrincipal::Human,
            live_handle_id: None,
            generation: 1,
            rights: vec![Read],
            required_rights: vec![Read],
            revoked: false,
            label: None,
        };
        request.resources.push(resource.clone());
        let scope = OperationAuthorizationScope::GlobalForOrigin(ExecutionOrigin::Agent);
        let permit = || sample_permit(op, now, scope.clone(), read_snapshot(op));
        log.record_decision(OperationAuthorizationDecisionResponse::permit(permit()))?;
        assert!(matches!(
            log.inspect_at(&request, now)?,
            OperationAuthorizationDecision::Ask(_)
        ));
        let mut grant = ResourceCapabilityGrant {
            kind,
            id: Some("a".into()),
            allowed_rights: vec![Read],
            live_handle_id: None,
            generation: Some(1),
            delegatable: true,
        };
        let review = |grant: ResourceCapabilityGrant| {
            let mut p = permit();
            p.resource_grants.push(grant);
            OperationAuthorizationDecisionResponse::permit(p)
        };
        let authority = [grant.clone()];
        assert!(
            log.record_reviewed_decision(&request, review(grant.clone()), &a, &authority)
                .is_err()
        );
        let mut elevated = grant.clone();
        elevated.allowed_rights.push(Write);
        assert!(
            log.record_reviewed_decision(&request, review(elevated), &b, &authority)
                .is_err()
        );
        assert!(
            log.record_reviewed_decision(&request, review(grant.clone()), &b, &authority)
                .is_err()
        );
        log.record_reviewed_decision(
            &request,
            review(grant.clone()),
            &CallerPrincipal::Human,
            &authority,
        )?;
        assert!(
            matches!(log.inspect_at(&request,now)?,OperationAuthorizationDecision::Permit(p) if p.granted_by == Some(CallerPrincipal::Human))
        );
        request.pipeline_input = Some(PipelineInputAuthorization {
            shape: "file".into(),
            canonical_value: None,
            value_digest: None,
            bound_field: None,
            provenance: Default::default(),
            resource: Some(ResourceDescriptor {
                id: "b".into(),
                ..resource
            }),
        });
        assert!(matches!(
            log.inspect_at(&request, now)?,
            OperationAuthorizationDecision::Ask(_)
        ));
        grant.id = Some("b".into());
        log.record_decision_for_request(&request, review(grant))?;
        assert!(matches!(
            log.evaluate_at(&request, now)?,
            OperationAuthorizationDecision::Permit(_)
        ));
        request
            .pipeline_input
            .as_mut()
            .unwrap()
            .resource
            .as_mut()
            .unwrap()
            .revoked = true;
        assert!(matches!(
            log.inspect_at(&request, now)?,
            OperationAuthorizationDecision::Deny(_)
        ));
        Ok(())
    }
    fn read_snapshot(operation: &str) -> TransitiveActionSubspaceSnapshot {
        TransitiveActionSubspaceSnapshot {
            operation: operation.to_owned(),
            subspace: "default".to_owned(),
            direct_effects: vec![Effect::Read],
            children: Vec::new(),
        }
    }

    fn base_time() -> Result<Timestamp> {
        Ok("2026-04-01T12:00:00Z".parse()?)
    }

    fn sample_permit(
        operation: &str,
        granted_at: Timestamp,
        scope: OperationAuthorizationScope,
        snapshot: TransitiveActionSubspaceSnapshot,
    ) -> OperationAuthorizationPermitDetails {
        OperationAuthorizationPermitDetails {
            pipeline_match: None,
            resource_grants: Vec::new(),
            granted_by: None,
            review_tx_id: None,
            delegatable: false,
            permit_id: Uuid::new_v4(),
            operation: operation.to_owned(),
            granted_at,
            grant_timespan: None,
            execution_timeout: None,
            max_uses: None,
            scope,
            argument_match: OperationAuthorizationArgumentMatch::AnyArguments,
            approved_subspace_snapshot: snapshot,
            rule_id: None,
            note: None,
        }
    }

    fn sample_request(
        operation: &str,
        snapshot: Option<TransitiveActionSubspaceSnapshot>,
        scope_context: OperationAuthorizationScopeContext,
    ) -> OperationAuthorizationDecisionRequest {
        OperationAuthorizationDecisionRequest {
            caller: None,
            argument_provenance: Default::default(),
            pipeline_input: None,
            resources: Vec::new(),
            operation: operation.to_owned(),
            argument_shapes: Vec::new(),
            canonical_arguments: Some(CanonicalOperationArguments {
                value: value!({ "resource": "demo" }),
            }),
            presented_arguments: None,
            subspace_snapshot: snapshot,
            origin: ExecutionOrigin::Agent,
            scope_context,
            parent_permit: None,
        }
    }

    #[test]
    fn revocation_can_cancel_only_jobs_using_the_grant() -> Result<()> {
        let now = base_time()?;
        let op = "example::Speak";
        let snapshot = read_snapshot(op);
        let request = sample_request(
            op,
            Some(snapshot.clone()),
            OperationAuthorizationScopeContext::default(),
        );
        for cancel in [false, true] {
            let log = OperationAuthorizationDecisionLog::in_memory();
            let permit = sample_permit(
                op,
                now,
                OperationAuthorizationScope::Session(ExecutionOrigin::Agent),
                snapshot.clone(),
            );
            let id = permit.permit_id;
            log.record_decision(OperationAuthorizationDecisionResponse::permit(permit))?;
            teamy_cancellation::CancellationToken::new()
                .with_scope(|scope| {
                    let job = log.for_job(&scope);
                    assert!(matches!(
                        job.evaluate_at(&request, now)?,
                        OperationAuthorizationDecision::Permit(_)
                    ));
                    log.revoke_with_cancellation(id, now, None, cancel)?;
                    assert_eq!(scope.is_cancelled(), cancel);
                    assert!(matches!(
                        job.evaluate_at(&request, now)?,
                        OperationAuthorizationDecision::Ask(_)
                    ));
                    eyre::Ok(())
                })
                .or_else(|e| {
                    if cancel
                        && e.downcast_ref::<teamy_cancellation::CancellationError>()
                            .is_some()
                    {
                        Ok(())
                    } else {
                        Err(e)
                    }
                })?;
        }
        Ok(())
    }

    #[tokio::test]
    async fn stacked_denial_and_ask_preserve_single_use() -> Result<()> {
        use crate::CloudTerrastodonExecutor;
        use crate::TestAuthenticationProvider;
        use cloud_terrastodon_cache::WorkCache;
        use std::sync::Arc;
        teamy_cancellation::CancellationToken::new()
            .with_async_scope(async |scope| {
                let first = OperationAuthorizationDecisionLog::in_memory();
                let second = OperationAuthorizationDecisionLog::in_memory();
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(TestAuthenticationProvider::offline("stack")?),
                    scope,
                )
                .with_origin(ExecutionOrigin::Agent)
                .with_authorization_policy(Arc::new(first.clone()));
                let op = "example::Once";
                let now = Timestamp::now();
                let mut permit = sample_permit(
                    op,
                    now,
                    OperationAuthorizationScope::Global,
                    read_snapshot(op),
                );
                permit.max_uses = Some(1);
                let id = permit.permit_id;
                first.record_decision(OperationAuthorizationDecisionResponse::permit(permit))?;
                let request = sample_request(op, Some(read_snapshot(op)), Default::default());
                let blocked = executor.with_authorization_policy(Arc::new(second.clone()));
                assert!(
                    blocked
                        .evaluate_authorization_request(&request)
                        .await
                        .is_err()
                );
                second.record_decision(OperationAuthorizationDecisionResponse::Deny(
                    OperationAuthorizationDenyDetails {
                        decided_at: now,
                        operation: op.into(),
                        reason: "denied".into(),
                        scope: OperationAuthorizationScope::Global,
                        rule_id: None,
                        rule_definition: None,
                    },
                ))?;
                assert!(
                    blocked
                        .evaluate_authorization_request(&request)
                        .await
                        .is_err()
                );
                assert_eq!(first.usage_count(id)?, 0);
                executor
                    .with_authorization_policy(Arc::new(first.clone()))
                    .evaluate_authorization_request(&request)
                    .await?;
                assert_eq!(first.usage_count(id)?, 1);
                eyre::Ok(())
            })
            .await
    }
    #[test]
    fn scoped_delegation_requires_exact_identity_and_consumes_parent_once() -> Result<()> {
        use crate::CallerPrincipal;
        let log = OperationAuthorizationDecisionLog::in_memory();
        let op = "delegated";
        let reviewer = CallerPrincipal::AgentChat {
            chat_id: "supervisor".into(),
        };
        let mut request = sample_request(op, Some(read_snapshot(op)), Default::default());
        request.scope_context.attempt_id = Some(Uuid::new_v4());
        request.caller = Some(CallerPrincipal::AgentChat {
            chat_id: "worker".into(),
        });
        let mut parent = sample_permit(
            op,
            Timestamp::now(),
            OperationAuthorizationScope::Thread("supervisor".into()),
            read_snapshot(op),
        );
        parent.delegatable = true;
        let parent_id = parent.permit_id;
        log.record_decision(OperationAuthorizationDecisionResponse::permit(parent))?;
        let scope = OperationAuthorizationScopeContext::default().with_thread_id("supervisor");
        let tx = Uuid::new_v4();
        let mut child = sample_permit(
            op,
            Timestamp::now(),
            OperationAuthorizationScope::one_call(&request)?,
            read_snapshot(op),
        );
        child.delegatable = true;
        child.review_tx_id = Some(tx);
        child.max_uses = Some(1);
        child.argument_match = OperationAuthorizationArgumentMatch::StructurallyEquivalent(
            request.canonical_arguments.clone().unwrap(),
        );
        let submit = |permit| {
            log.record_review_with_scope(
                tx,
                &reviewer,
                [(
                    request.clone(),
                    OperationAuthorizationDecisionResponse::permit(permit),
                    vec![],
                )],
                Some(&scope),
            )
        };
        let mut wrong = child.clone();
        wrong.approved_subspace_snapshot = read_snapshot("other");
        assert!(submit(wrong).is_err());
        let mut wrong = child.clone();
        wrong.argument_match = OperationAuthorizationArgumentMatch::StructurallyEquivalent(
            CanonicalOperationArguments {
                value: value!({"resource":"other"}),
            },
        );
        assert!(submit(wrong).is_err());
        assert_eq!(log.usage_count(parent_id)?, 0);
        let revision = log.revision();
        submit(child.clone())?;
        submit(child.clone())?;
        assert!(log.revision() > revision);
        assert_eq!(log.usage_count(parent_id)?, 1);
        let OperationAuthorizationDecision::Permit(granted) =
            log.inspect_at(&request, Timestamp::now())?
        else {
            panic!("missing delegated grant");
        };
        assert_eq!(granted.permit_id, child.permit_id);
        assert!(!granted.delegatable);
        Ok(())
    }

    #[tokio::test]
    async fn stack_spends_saved_and_confirmation_and_retains_job() -> Result<()> {
        use crate::CallerPrincipal;
        for shared in [true, false] {
            let token = teamy_cancellation::CancellationToken::new();
            let result = token
                .with_async_scope(async |scope| {
                    let saved = OperationAuthorizationDecisionLog::in_memory();
                    let confirmations = if shared {
                        saved.clone()
                    } else {
                        OperationAuthorizationDecisionLog::in_memory()
                    };
                    let job = confirmations.for_job(&scope);
                    let op = "confirmed";
                    let mut request =
                        sample_request(op, Some(read_snapshot(op)), Default::default());
                    request.scope_context.attempt_id = Some(Uuid::new_v4());
                    let now = Timestamp::now();
                    let mut confirmation = sample_permit(
                        op,
                        now,
                        OperationAuthorizationScope::one_call(&request)?,
                        read_snapshot(op),
                    );
                    confirmation.max_uses = Some(1);
                    let once = confirmation.permit_id;
                    confirmations.record_reviewed_decision(
                        &request,
                        OperationAuthorizationDecisionResponse::permit(confirmation),
                        &CallerPrincipal::Human,
                        &[],
                    )?;
                    let permit = sample_permit(
                        op,
                        now,
                        OperationAuthorizationScope::Session(ExecutionOrigin::Agent),
                        read_snapshot(op),
                    );
                    let id = permit.permit_id;
                    saved.record_decision(OperationAuthorizationDecisionResponse::permit(
                        permit.clone(),
                    ))?;
                    super::admit_stack(&request, async {
                        assert!(matches!(
                            saved.evaluate_at(&request, now).unwrap(),
                            OperationAuthorizationDecision::Permit(_)
                        ));
                        assert!(matches!(
                            job.cell_confirmation_at(&request, now, true).unwrap(),
                            OperationAuthorizationDecision::Permit(_)
                        ));
                        Ok(())
                    })
                    .await?;
                    assert_eq!(saved.usage_count(id)?, 1);
                    assert_eq!(confirmations.usage_count(once)?, 1);
                    request.parent_permit = Some(Box::new(permit));
                    assert!(matches!(
                        saved.inspect_at(&request, now)?,
                        OperationAuthorizationDecision::Abstain
                    ));
                    saved.revoke_with_cancellation(id, now, None, true)?;
                    assert!(saved.inspect_at(&request, now).is_err());
                    assert!(scope.is_cancelled());
                    eyre::Ok(())
                })
                .await;
            if let Err(error) = result {
                assert!(
                    error
                        .downcast_ref::<teamy_cancellation::CancellationError>()
                        .is_some(),
                    "{error:#}"
                );
            }
        }
        Ok(())
    }

    #[tokio::test]
    async fn notebook_authority_cannot_be_restored_by_context_changes() -> Result<()> {
        use crate::CallerPrincipal;
        use crate::CloudTerrastodonExecutor;
        use crate::TestAuthenticationProvider;
        use cloud_terrastodon_cache::WorkCache;
        use std::sync::Arc;
        teamy_cancellation::CancellationToken::new()
            .with_async_scope(async |scope| {
                let context = OperationAuthorizationScopeContext::default()
                    .with_notebook_id("nb")
                    .with_cell_id("cell");
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(TestAuthenticationProvider::offline("cell")?),
                    scope,
                )
                .with_scope_context(context.clone());
                assert!(matches!(
                    executor.caller(),
                    CallerPrincipal::NotebookCell { .. }
                ));
                assert_eq!(
                    executor
                        .clone()
                        .with_caller(CallerPrincipal::Human)
                        .caller(),
                    executor.caller()
                );
                assert_eq!(
                    executor.with_scope_context(Default::default()).caller(),
                    executor.caller()
                );
                let mut request =
                    sample_request("read", Some(read_snapshot("read")), context.clone());
                request.origin = ExecutionOrigin::User;
                request.caller = Some(executor.caller().clone());
                let (admitted, _) = executor.admit_stage(request.clone()).await?;
                assert!(admitted.admitted_stage().is_some());
                assert!(admitted.with_read_only_policy().admitted_stage().is_none());
                assert!(
                    admitted
                        .with_scope_context(context.clone())
                        .admitted_stage()
                        .is_none()
                );
                let chat = CallerPrincipal::from_scope(
                    ExecutionOrigin::User,
                    &context.with_thread_id("c1"),
                );
                for scope in [
                    OperationAuthorizationScope::GlobalForOrigin(ExecutionOrigin::User),
                    OperationAuthorizationScope::AllNotebooks(ExecutionOrigin::User),
                ] {
                    let permit =
                        sample_permit("read", Timestamp::now(), scope, read_snapshot("read"));
                    assert!(permit.matches_identity(&request));
                    let mut launched = request.clone();
                    launched.caller = Some(chat.clone());
                    assert!(!permit.matches_identity(&launched));
                }
                eyre::Ok(())
            })
            .await
    }

    #[test]
    fn retry_after_review_publication_failure_is_idempotent() -> Result<()> {
        let dir = tempdir()?;
        let path = dir.path().join("decision-log.ndjson");
        let tx = Uuid::new_v4();
        for _ in 0..2 {
            let mut permit = sample_permit(
                "read",
                base_time()?,
                OperationAuthorizationScope::ToolCall("pending".into()),
                read_snapshot("read"),
            );
            permit.review_tx_id = Some(tx);
            let log = OperationAuthorizationDecisionLog::open(path.clone())?;
            log.record_decision(OperationAuthorizationDecisionResponse::permit(permit))?;
            assert_eq!(log.revision(), 1);
        }
        assert_eq!(std::fs::read_to_string(path)?.lines().count(), 1);
        Ok(())
    }
    #[test]
    fn concurrent_handles_preserve_uses_and_recover_torn_tail() -> Result<()> {
        use std::io::Write;
        let dir = tempdir()?;
        let path = dir.path().join("decision-log.ndjson");
        let a = OperationAuthorizationDecisionLog::open_shared(path.clone())?;
        let b = OperationAuthorizationDecisionLog::open(path.clone())?;
        let now = base_time()?;
        let permit = sample_permit(
            "read",
            now,
            OperationAuthorizationScope::Global,
            read_snapshot("read"),
        );
        let id = permit.permit_id;
        a.record_decision(OperationAuthorizationDecisionResponse::permit(permit))?;
        std::thread::scope(|s| {
            for log in [&a, &b] {
                s.spawn(move || {
                    for _ in 0..8 {
                        log.record_use(id, "read", now).unwrap();
                    }
                });
            }
        });
        fs::OpenOptions::new()
            .append(true)
            .open(&path)?
            .write_all(b"{\"partial\":")?;
        assert_eq!(
            OperationAuthorizationDecisionLog::open_shared(path.clone())?.usage_count(id)?,
            16
        );
        b.record_use(id, "read", now)?;
        assert_eq!(
            OperationAuthorizationDecisionLog::open(path)?.usage_count(id)?,
            17
        );
        Ok(())
    }
    #[test]
    fn two_operations_race_for_one_use_in_eight_hours() -> Result<()> {
        let dir = tempdir()?;
        let path = dir.path().join("shared.ndjson");
        let log = OperationAuthorizationDecisionLog::open(path.clone())?;
        let start = base_time()?;
        let id = Uuid::new_v4();
        let request = |op: &str| sample_request(op, Some(read_snapshot(op)), Default::default());
        for op in ["list", "show"] {
            let mut permit = sample_permit(
                op,
                start,
                OperationAuthorizationScope::Global,
                read_snapshot(op),
            );
            permit.permit_id = id;
            permit.grant_timespan = Some(8.hours());
            permit.max_uses = Some(1);
            log.record_decision(OperationAuthorizationDecisionResponse::permit(permit))?;
            for (at, allowed) in [
                (start - 1.nanosecond(), false),
                (start, true),
                (start + 8.hours() - 1.nanosecond(), true),
                (start + 8.hours(), false),
            ] {
                assert_eq!(
                    matches!(
                        log.inspect_at(&request(op), at)?,
                        OperationAuthorizationDecision::Permit(_)
                    ),
                    allowed
                );
            }
        }
        let barrier = std::sync::Barrier::new(2);
        let admitted = std::thread::scope(|scope| {
            let dispatch = |op| {
                let fresh = OperationAuthorizationDecisionLog::open(path.clone()).unwrap();
                barrier.wait();
                matches!(
                    fresh.evaluate_at(&request(op), start).unwrap(),
                    OperationAuthorizationDecision::Permit(_)
                )
            };
            let a = scope.spawn(move || dispatch("list"));
            let b = scope.spawn(move || dispatch("show"));
            usize::from(a.join().unwrap()) + usize::from(b.join().unwrap())
        });
        assert_eq!(admitted, 1);
        let reopened = OperationAuthorizationDecisionLog::open(path)?;
        for op in ["show", "list"] {
            assert!(matches!(
                reopened.evaluate_at(&request(op), start)?,
                OperationAuthorizationDecision::Ask(_)
            ));
        }
        assert_eq!(reopened.usage_count(id)?, 1);
        Ok(())
    }

    #[test]
    fn concurrent_dispatch_consumes_only_the_last_available_use() -> Result<()> {
        let log = OperationAuthorizationDecisionLog::in_memory();
        let now = base_time()?;
        let op = "example::Speak";
        let snapshot = read_snapshot(op);
        let mut permit = sample_permit(
            op,
            now,
            OperationAuthorizationScope::Session(ExecutionOrigin::Agent),
            snapshot.clone(),
        );
        permit.max_uses = Some(1);
        let id = permit.permit_id;
        log.record_decision(OperationAuthorizationDecisionResponse::permit(permit))?;
        let request = sample_request(
            op,
            Some(snapshot),
            OperationAuthorizationScopeContext::default(),
        );
        let barrier = std::sync::Barrier::new(2);
        let admitted = std::thread::scope(|scope| {
            let dispatch = || {
                barrier.wait();
                matches!(
                    log.evaluate_at(&request, now).unwrap(),
                    OperationAuthorizationDecision::Permit(_)
                )
            };
            let first = scope.spawn(dispatch);
            let second = scope.spawn(dispatch);
            usize::from(first.join().unwrap()) + usize::from(second.join().unwrap())
        });
        assert_eq!(admitted, 1);
        assert_eq!(log.usage_count(id)?, 1);
        Ok(())
    }

    #[test]
    fn round_trips_decision_response_and_log_entries_with_facet_json() -> Result<()> {
        let granted_at = base_time()?;
        let mut permit = sample_permit(
            "example::Deploy",
            granted_at,
            OperationAuthorizationScope::Thread("thread-42".to_owned()),
            TransitiveActionSubspaceSnapshot {
                operation: "example::Deploy".to_owned(),
                subspace: "apply".to_owned(),
                direct_effects: vec![Effect::Read, Effect::Write],
                children: vec![read_snapshot("example::Verify")],
            },
        );
        permit.grant_timespan = Some(8.hours());
        permit.execution_timeout = Some(Duration::from_secs(30));
        permit.max_uses = Some(3);
        permit.argument_match = OperationAuthorizationArgumentMatch::StructurallyEquivalent(
            CanonicalOperationArguments {
                value: value!({ "env": "staging", "replicas": 2 }),
            },
        );
        permit.rule_id = Some("rule-1".to_owned());
        permit.note = Some("approved for staging rollout".to_owned());

        let response = OperationAuthorizationDecisionResponse::permit(permit.clone());
        let response_json = facet_json::to_string(&response)?;
        let decoded_response: OperationAuthorizationDecisionResponse =
            facet_json::from_str(&response_json)?;
        assert_eq!(decoded_response, response);

        let entries = [
            OperationAuthorizationDecisionLogEntry::DecisionRecorded(response),
            OperationAuthorizationDecisionLogEntry::PermitUsed {
                permit_id: permit.permit_id,
                used_at: granted_at,
                operation: permit.operation.clone(),
            },
            OperationAuthorizationDecisionLogEntry::PermitRevoked {
                permit_id: permit.permit_id,
                revoked_at: granted_at,
                reason: Some("no longer needed".to_owned()),
            },
        ];
        for entry in entries {
            let encoded = facet_json::to_string(&entry)?;
            let decoded: OperationAuthorizationDecisionLogEntry = facet_json::from_str(&encoded)?;
            assert_eq!(decoded, entry);
        }
        Ok(())
    }

    #[test]
    fn chat_parity_shared_log_keeps_transient_uses_and_observes_external_revocation() -> Result<()>
    {
        let dir = tempdir()?;
        let path = dir.path().join("decisions.ndjson");
        let now = base_time()?;
        let recorded = OperationAuthorizationDecisionLog::open_shared(path.clone())?;
        let mut once = sample_permit(
            "once",
            now,
            OperationAuthorizationScope::Turn("one".into()),
            read_snapshot("once"),
        );
        once.max_uses = Some(1);
        recorded.record_decision(OperationAuthorizationDecisionResponse::permit(once.clone()))?;
        let persistent = sample_permit(
            "saved",
            now,
            OperationAuthorizationScope::Global,
            read_snapshot("saved"),
        );
        recorded.record_decision(OperationAuthorizationDecisionResponse::permit(
            persistent.clone(),
        ))?;
        let other = OperationAuthorizationDecisionLog::open(path.clone())?;
        assert!(other.history_for_operation("once")?.is_empty());
        other.revoke_permit(persistent.permit_id, now, None)?;
        let next = OperationAuthorizationDecisionLog::open_shared(path.clone())?;
        let request = sample_request(
            "once",
            Some(read_snapshot("once")),
            OperationAuthorizationScopeContext::default().with_turn_id("one"),
        );
        assert!(matches!(
            next.inspect_at(&request, now)?,
            OperationAuthorizationDecision::Permit(_)
        ));
        assert_eq!(recorded.usage_count(once.permit_id)?, 0);
        assert!(matches!(
            next.evaluate_at(&request, now)?,
            OperationAuthorizationDecision::Permit(_)
        ));
        let again = OperationAuthorizationDecisionLog::open_shared(path)?;
        assert_eq!(again.usage_count(once.permit_id)?, 1);
        assert!(matches!(
            again.evaluate_at(&request, now)?,
            OperationAuthorizationDecision::Ask(_)
        ));
        let saved = sample_request("saved", Some(read_snapshot("saved")), Default::default());
        assert!(matches!(
            recorded.evaluate_at(&saved, now)?,
            OperationAuthorizationDecision::Ask(_)
        ));
        Ok(())
    }

    #[test]
    fn persists_global_and_thread_decisions_only() -> Result<()> {
        let dir = tempdir()?;
        let path = dir.path().join("nested").join("decisions.ndjson");
        let now = base_time()?;
        let log = OperationAuthorizationDecisionLog::open(path.clone())?;

        let global_permit = sample_permit(
            "example::GlobalOp",
            now,
            OperationAuthorizationScope::Global,
            read_snapshot("example::GlobalOp"),
        );
        let thread_permit = sample_permit(
            "example::ThreadOp",
            now,
            OperationAuthorizationScope::Thread("thread-1".to_owned()),
            read_snapshot("example::ThreadOp"),
        );
        let turn_permit = sample_permit(
            "example::TurnOp",
            now,
            OperationAuthorizationScope::Turn("turn-1".to_owned()),
            read_snapshot("example::TurnOp"),
        );
        let tool_call_permit = sample_permit(
            "example::ToolCallOp",
            now,
            OperationAuthorizationScope::ToolCall("call-1".to_owned()),
            read_snapshot("example::ToolCallOp"),
        );

        log.record_decision(OperationAuthorizationDecisionResponse::permit(
            global_permit.clone(),
        ))?;
        log.record_decision(OperationAuthorizationDecisionResponse::permit(
            thread_permit.clone(),
        ))?;
        log.record_decision(OperationAuthorizationDecisionResponse::permit(
            turn_permit.clone(),
        ))?;
        log.record_decision(OperationAuthorizationDecisionResponse::permit(
            tool_call_permit.clone(),
        ))?;

        let context = OperationAuthorizationScopeContext::default()
            .with_thread_id("thread-1")
            .with_turn_id("turn-1")
            .with_tool_call_id("call-1");

        // All four permits work in memory before reload.
        assert!(matches!(
            log.evaluate_at(
                &sample_request(
                    "example::TurnOp",
                    Some(read_snapshot("example::TurnOp")),
                    context.clone(),
                ),
                now,
            )?,
            OperationAuthorizationDecision::Permit(_)
        ));
        assert!(matches!(
            log.evaluate_at(
                &sample_request(
                    "example::ToolCallOp",
                    Some(read_snapshot("example::ToolCallOp")),
                    context.clone(),
                ),
                now,
            )?,
            OperationAuthorizationDecision::Permit(_)
        ));
        assert_eq!(log.usage_count(turn_permit.permit_id)?, 1);
        assert_eq!(log.usage_count(tool_call_permit.permit_id)?, 1);

        // Consume one use of the global permit so its PermitUsed event also persists.
        assert!(matches!(
            log.evaluate_at(
                &sample_request(
                    "example::GlobalOp",
                    Some(read_snapshot("example::GlobalOp")),
                    context.clone(),
                ),
                now,
            )?,
            OperationAuthorizationDecision::Permit(_)
        ));

        // Reload from disk: Global and Thread survive, Turn and ToolCall do not.
        let reloaded = OperationAuthorizationDecisionLog::open(path)?;
        assert_eq!(
            reloaded.history_for_operation("example::GlobalOp")?.len(),
            1
        );
        assert_eq!(
            reloaded.history_for_operation("example::ThreadOp")?.len(),
            1
        );
        assert!(
            reloaded
                .history_for_operation("example::TurnOp")?
                .is_empty()
        );
        assert!(
            reloaded
                .history_for_operation("example::ToolCallOp")?
                .is_empty()
        );
        assert_eq!(reloaded.usage_count(global_permit.permit_id)?, 1);
        assert_eq!(reloaded.usage_count(turn_permit.permit_id)?, 0);

        assert!(matches!(
            reloaded.evaluate_at(
                &sample_request(
                    "example::ThreadOp",
                    Some(read_snapshot("example::ThreadOp")),
                    context.clone(),
                ),
                now,
            )?,
            OperationAuthorizationDecision::Permit(_)
        ));
        assert!(matches!(
            reloaded.evaluate_at(
                &sample_request(
                    "example::TurnOp",
                    Some(read_snapshot("example::TurnOp")),
                    context.clone(),
                ),
                now,
            )?,
            OperationAuthorizationDecision::Ask(_)
        ));
        assert!(matches!(
            reloaded.evaluate_at(
                &sample_request(
                    "example::ToolCallOp",
                    Some(read_snapshot("example::ToolCallOp")),
                    context,
                ),
                now,
            )?,
            OperationAuthorizationDecision::Ask(_)
        ));
        Ok(())
    }

    #[tokio::test]
    async fn chat_parity_only_shares_a_charge_inside_one_policy_stack() -> Result<()> {
        let log = OperationAuthorizationDecisionLog::in_memory();
        let now = base_time()?;
        let snapshot = read_snapshot("example::OnceOp");
        let mut permit = sample_permit(
            "example::OnceOp",
            now,
            OperationAuthorizationScope::Global,
            snapshot.clone(),
        );
        permit.max_uses = Some(1);
        log.record_decision(OperationAuthorizationDecisionResponse::permit(
            permit.clone(),
        ))?;
        let request = sample_request("example::OnceOp", Some(snapshot), Default::default());
        super::admission_scope(&request, async {
            let expected = OperationAuthorizationDecision::permit(permit.clone());
            assert_eq!(log.evaluate_at(&request, now)?, expected);
            assert_eq!(log.clone().evaluate_at(&request, now)?, expected);
            assert_eq!(log.usage_count(permit.permit_id)?, 1);
            assert!(matches!(
                super::admission_scope(&request, async { log.evaluate_at(&request, now) }).await?,
                OperationAuthorizationDecision::Ask(_)
            ));
            assert!(matches!(
                log.evaluate_at(&request.clone(), now)?,
                OperationAuthorizationDecision::Ask(_)
            ));
            log.revoke_permit(permit.permit_id, now, None)?;
            assert!(matches!(
                log.evaluate_at(&request, now)?,
                OperationAuthorizationDecision::Ask(_)
            ));
            Ok(())
        })
        .await
    }

    #[test]
    fn enforces_max_uses_and_asks_after_exhaustion() -> Result<()> {
        let log = OperationAuthorizationDecisionLog::in_memory();
        let now = base_time()?;
        let snapshot = read_snapshot("example::OnceOp");
        let mut permit = sample_permit(
            "example::OnceOp",
            now,
            OperationAuthorizationScope::Global,
            snapshot.clone(),
        );
        permit.max_uses = Some(1);
        log.record_decision(OperationAuthorizationDecisionResponse::permit(
            permit.clone(),
        ))?;

        let request = sample_request(
            "example::OnceOp",
            Some(snapshot),
            OperationAuthorizationScopeContext::default(),
        );

        let first = log.evaluate_at(&request, now)?;
        assert_eq!(
            first,
            OperationAuthorizationDecision::permit(permit.clone())
        );
        assert_eq!(log.usage_count(permit.permit_id)?, 1);

        match log.evaluate_at(&request, now)? {
            OperationAuthorizationDecision::Ask(ask) => {
                assert_eq!(ask.last_granted_at, Some(now));
                assert!(ask.stale_permit.is_none());
                assert!(ask.reason.as_deref().is_some_and(|r| r.contains("1")));
            }
            other => panic!("expected Ask after exhausting max_uses, got {other:?}"),
        }
        Ok(())
    }

    #[test]
    fn enforces_grant_timespan_expiration_with_last_granted_at() -> Result<()> {
        let log = OperationAuthorizationDecisionLog::in_memory();
        let granted_at = base_time()?;
        let snapshot = read_snapshot("example::TimedOp");
        let mut permit = sample_permit(
            "example::TimedOp",
            granted_at,
            OperationAuthorizationScope::Global,
            snapshot.clone(),
        );
        permit.grant_timespan = Some(8.hours());
        log.record_decision(OperationAuthorizationDecisionResponse::permit(
            permit.clone(),
        ))?;

        let request = sample_request(
            "example::TimedOp",
            Some(snapshot),
            OperationAuthorizationScopeContext::default(),
        );

        let before_expiry = granted_at
            .to_zoned_datetime(TimeZone::UTC)
            .checked_add(Span::new().hours(7).minutes(59))?
            .timestamp();
        assert!(matches!(
            log.evaluate_at(&request, before_expiry)?,
            OperationAuthorizationDecision::Permit(_)
        ));

        let at_expiry = granted_at
            .to_zoned_datetime(TimeZone::UTC)
            .checked_add(8.hours())?
            .timestamp();
        match log.evaluate_at(&request, at_expiry)? {
            OperationAuthorizationDecision::Ask(ask) => {
                assert_eq!(ask.last_granted_at, Some(granted_at));
                assert!(ask.stale_permit.is_none());
                assert!(ask.reason.as_deref().is_some_and(|r| r.contains("expired")));
            }
            other => panic!("expected Ask at expiration boundary, got {other:?}"),
        }

        // Also verify calendar spans (such as 7 days).
        let mut weekly = sample_permit(
            "example::WeeklyOp",
            granted_at,
            OperationAuthorizationScope::Global,
            read_snapshot("example::WeeklyOp"),
        );
        weekly.grant_timespan = Some(7.days());
        let expected_weekly_expiry: Timestamp = "2026-04-08T12:00:00Z".parse()?;
        assert_eq!(weekly.expires_at()?, Some(expected_weekly_expiry));
        assert!(!weekly.is_expired_at(before_expiry)?);
        assert!(weekly.is_expired_at(expected_weekly_expiry)?);
        Ok(())
    }

    #[test]
    fn fails_closed_into_stale_permit_ask_on_subspace_drift() -> Result<()> {
        let log = OperationAuthorizationDecisionLog::in_memory();
        let granted_at = base_time()?;
        let original_snapshot = read_snapshot("example::UpgradedOp");
        let permit = sample_permit(
            "example::UpgradedOp",
            granted_at,
            OperationAuthorizationScope::Global,
            original_snapshot,
        );
        log.record_decision(OperationAuthorizationDecisionResponse::permit(
            permit.clone(),
        ))?;

        // Case 1: operation gains Effect::Write.
        let escalated_snapshot = TransitiveActionSubspaceSnapshot {
            operation: "example::UpgradedOp".to_owned(),
            subspace: "default".to_owned(),
            direct_effects: vec![Effect::Read, Effect::Write],
            children: Vec::new(),
        };
        let escalated_request = sample_request(
            "example::UpgradedOp",
            Some(escalated_snapshot),
            OperationAuthorizationScopeContext::default(),
        );
        match log.evaluate_at(&escalated_request, granted_at)? {
            OperationAuthorizationDecision::Ask(ask) => {
                assert_eq!(ask.last_granted_at, Some(granted_at));
                let stale = ask.stale_permit.as_ref().expect("expected stale_permit");
                assert_eq!(stale.permit_id, permit.permit_id);
                assert_eq!(stale.granted_at, granted_at);
                assert!(stale.drift_diagnostic.contains("Write"));
                assert!(
                    ask.format_diagnostic("example::UpgradedOp")
                        .contains(&granted_at.to_string())
                );
            }
            other => panic!("expected Ask with stale_permit on effect escalation, got {other:?}"),
        }

        // Case 2: operation gains a new child call.
        let new_child_snapshot = TransitiveActionSubspaceSnapshot {
            operation: "example::UpgradedOp".to_owned(),
            subspace: "default".to_owned(),
            direct_effects: vec![Effect::Read],
            children: vec![read_snapshot("example::NewChild")],
        };
        let child_request = sample_request(
            "example::UpgradedOp",
            Some(new_child_snapshot),
            OperationAuthorizationScopeContext::default(),
        );
        match log.evaluate_at(&child_request, granted_at)? {
            OperationAuthorizationDecision::Ask(ask) => {
                let stale = ask.stale_permit.as_ref().expect("expected stale_permit");
                assert_eq!(stale.permit_id, permit.permit_id);
                assert!(stale.drift_diagnostic.contains("example::NewChild"));
            }
            other => panic!("expected Ask with stale_permit on added child, got {other:?}"),
        }

        // Case 3: missing snapshot fails closed.
        let missing_snapshot_request = sample_request(
            "example::UpgradedOp",
            None,
            OperationAuthorizationScopeContext::default(),
        );
        assert!(matches!(
            log.evaluate_at(&missing_snapshot_request, granted_at)?,
            OperationAuthorizationDecision::Ask(_)
        ));
        Ok(())
    }

    #[test]
    fn deny_takes_precedence_over_earlier_permit_and_parent_permit() -> Result<()> {
        let log = OperationAuthorizationDecisionLog::in_memory();
        let now = base_time()?;
        let snapshot = read_snapshot("example::SensitiveOp");
        let permit = sample_permit(
            "example::SensitiveOp",
            now,
            OperationAuthorizationScope::Global,
            snapshot.clone(),
        );
        log.record_decision(OperationAuthorizationDecisionResponse::permit(
            permit.clone(),
        ))?;

        let deny = OperationAuthorizationDenyDetails {
            decided_at: now,
            operation: "example::SensitiveOp".to_owned(),
            reason: "blocked by operator".to_owned(),
            scope: OperationAuthorizationScope::Thread("thread-9".to_owned()),
            rule_id: Some("operator-deny".to_owned()),
            rule_definition: None,
        };
        log.record_decision(OperationAuthorizationDecisionResponse::Deny(deny.clone()))?;

        let thread_context =
            OperationAuthorizationScopeContext::default().with_thread_id("thread-9");
        let request = sample_request(
            "example::SensitiveOp",
            Some(snapshot.clone()),
            thread_context.clone(),
        );
        assert_eq!(
            log.evaluate_at(&request, now)?,
            OperationAuthorizationDecision::Deny(deny.clone())
        );

        // Even with a parent_permit, an explicit Deny still wins.
        let mut child_request =
            sample_request("example::SensitiveOp", Some(snapshot), thread_context);
        child_request.parent_permit = Some(Box::new(permit));
        assert_eq!(
            log.evaluate_at(&child_request, now)?,
            OperationAuthorizationDecision::Deny(deny)
        );

        // Without a matching Deny, a nested child carrying parent_permit abstains.
        let other_thread_child = OperationAuthorizationDecisionRequest {
            scope_context: OperationAuthorizationScopeContext::default()
                .with_thread_id("thread-other"),
            ..child_request
        };
        assert_eq!(
            log.evaluate_at(&other_thread_child, now)?,
            OperationAuthorizationDecision::Abstain
        );
        Ok(())
    }

    #[test]
    fn caller_relative_requires_authenticated_identity_and_fixed_fields() {
        use crate::CallerPrincipal;
        let mut request =
            sample_request("read", None, OperationAuthorizationScopeContext::default());
        let rule = OperationAuthorizationArgumentMatch::CallerRelative {
            reviewed: CanonicalOperationArguments::new(value!({"chat_id":["a"],"key":1})),
            caller_bound_fields: vec!["chat_id".into()],
        };
        request.canonical_arguments = Some(CanonicalOperationArguments::new(
            value!({"chat_id":["b"],"key":1}),
        ));
        assert!(!rule.matches(&request));
        request.scope_context = request.scope_context.with_thread_id("b");
        assert!(rule.matches(&request));
        request.caller = Some(CallerPrincipal::AnonymousAgent);
        assert!(!rule.matches(&request));
        request.caller = Some(CallerPrincipal::AgentChat {
            chat_id: "a".into(),
        });
        assert!(!rule.matches(&request));
        request.caller = None;
        request.canonical_arguments = Some(CanonicalOperationArguments::new(
            value!({"chat_id":["b"],"key":2}),
        ));
        assert!(!rule.matches(&request));
    }
    #[test]
    fn hidden_values_are_hashed_and_match_only_the_original_input() -> Result<()> {
        use crate::FieldProvenancePath;
        use crate::OutputDisclosureChoice;
        use crate::PipelineInputAuthorization;
        use crate::ReviewResponseDraft;
        use crate::ValueProvenance;
        let dir = tempdir()?;
        let path = dir.path().join("decision-log.ndjson");
        let now = base_time()?;
        let mut request = sample_request(
            "read",
            Some(read_snapshot("read")),
            OperationAuthorizationScopeContext::default().with_fresh_tool_call_id(),
        );
        let hidden = ValueProvenance::new().mark_hidden();
        request.canonical_arguments = Some(CanonicalOperationArguments::new(
            value!({"key":"private-argument"}),
        ));
        request
            .argument_provenance
            .insert(FieldProvenancePath::parse("key")?, hidden.clone());
        request.pipeline_input = Some(PipelineInputAuthorization {
            shape: "text".into(),
            canonical_value: Some(value!("private-pipe")),
            value_digest: None,
            bound_field: None,
            resource: None,
            provenance: hidden,
        });
        let ReviewResponseDraft::Permit(mut draft) = ReviewResponseDraft::allow_once(&request)?
        else {
            panic!()
        };
        assert_eq!(
            draft.output_disclosure,
            OutputDisclosureChoice::KeepHiddenFromModel
        );
        draft.max_uses = Some(2);
        assert!(draft.validate().is_err());
        draft.scope = OperationAuthorizationScope::Global;
        let permit = draft.into_permit_details(&request, now)?;
        OperationAuthorizationDecisionLog::open(path.clone())?.record_decision_for_request(
            &request,
            OperationAuthorizationDecisionResponse::permit(permit),
        )?;
        let data = std::fs::read_to_string(&path)?;
        for secret in ["private-argument", "private-pipe"] {
            assert!(!data.contains(secret));
            assert!(
                data.contains(&PipelineInputAuthorization::compute_value_digest(
                    &facet_value::Value::from(secret)
                ))
            );
        }
        let log = OperationAuthorizationDecisionLog::open(path)?;
        assert!(matches!(
            log.evaluate_at(&request, now)?,
            OperationAuthorizationDecision::Permit(_)
        ));
        request.pipeline_input.as_mut().unwrap().canonical_value = Some(value!("changed"));
        assert!(matches!(
            log.evaluate_at(&request, now)?,
            OperationAuthorizationDecision::Ask(_)
        ));
        request.pipeline_input.as_mut().unwrap().canonical_value = Some(value!("private-pipe"));
        let digest = PipelineInputAuthorization::compute_value_digest(&value!("private-argument"));
        request.canonical_arguments =
            Some(CanonicalOperationArguments::new(value!({"key":digest})));
        assert!(matches!(
            log.evaluate_at(&request, now)?,
            OperationAuthorizationDecision::Ask(_)
        ));
        Ok(())
    }
    #[test]
    fn legacy_log_omitting_v2_fields_still_authorizes() -> Result<()> {
        let dir = tempdir()?;
        let path = dir.path().join("decision-log.ndjson");
        let now = base_time()?;
        let snapshot = read_snapshot("read");
        let permit = sample_permit(
            "read",
            now,
            OperationAuthorizationScope::Global,
            snapshot.clone(),
        );
        let entry = OperationAuthorizationDecisionLogEntry::DecisionRecorded(
            OperationAuthorizationDecisionResponse::permit(permit),
        );
        let mut line = facet_json::to_string(&entry)?;
        for field in [
            "pipeline_match",
            "resource_grants",
            "granted_by",
            "review_tx_id",
        ] {
            for empty in ["null", "[]"] {
                line = line.replace(&format!("\"{field}\":{empty},"), "");
            }
            assert!(!line.contains(field));
        }
        std::fs::write(&path, format!("{line}\n"))?;
        let request = sample_request(
            "read",
            Some(snapshot),
            OperationAuthorizationScopeContext::default(),
        );
        assert!(matches!(
            OperationAuthorizationDecisionLog::open(path)?.evaluate_at(&request, now)?,
            OperationAuthorizationDecision::Permit(_)
        ));
        Ok(())
    }
    #[test]
    fn revoke_permit_invalidates_active_permit_across_reload() -> Result<()> {
        let dir = tempdir()?;
        let path = dir.path().join("decisions.ndjson");
        let now = base_time()?;
        let log = OperationAuthorizationDecisionLog::open(path.clone())?;
        let snapshot = read_snapshot("example::RevocableOp");
        let permit = sample_permit(
            "example::RevocableOp",
            now,
            OperationAuthorizationScope::Global,
            snapshot.clone(),
        );
        log.record_decision(OperationAuthorizationDecisionResponse::permit(
            permit.clone(),
        ))?;

        let request = sample_request(
            "example::RevocableOp",
            Some(snapshot),
            OperationAuthorizationScopeContext::default(),
        );
        assert!(matches!(
            log.evaluate_at(&request, now)?,
            OperationAuthorizationDecision::Permit(_)
        ));

        log.revoke_permit(
            permit.permit_id,
            now,
            Some("credentials rotated".to_owned()),
        )?;

        assert!(matches!(
            log.evaluate_at(&request, now)?,
            OperationAuthorizationDecision::Ask(_)
        ));

        let reloaded = OperationAuthorizationDecisionLog::open(path)?;
        match reloaded.evaluate_at(&request, now)? {
            OperationAuthorizationDecision::Ask(ask) => {
                assert_eq!(ask.last_granted_at, Some(now));
                assert!(ask.reason.as_deref().is_some_and(|r| r.contains("revoked")));
            }
            other => panic!("expected Ask after reloading revoked permit, got {other:?}"),
        }
        Ok(())
    }

    #[tokio::test]
    async fn rejects_malformed_ndjson_and_supports_async_policy_trait() -> Result<()> {
        let dir = tempdir()?;
        let bad_path = dir.path().join("corrupt.ndjson");
        fs::write(&bad_path, "\n{not valid json\n")?;
        assert!(OperationAuthorizationDecisionLog::open(bad_path).is_err());

        let log = OperationAuthorizationDecisionLog::in_memory();
        let request = sample_request(
            "example::UnknownOp",
            Some(read_snapshot("example::UnknownOp")),
            OperationAuthorizationScopeContext::default(),
        );
        let decision = log.evaluate(&request).await?;
        assert!(matches!(decision, OperationAuthorizationDecision::Ask(_)));
        Ok(())
    }

    #[test]
    fn inspect_does_not_consume_uses_and_active_permits_filter_by_scope() -> Result<()> {
        let log = OperationAuthorizationDecisionLog::in_memory();
        let now = Timestamp::from_second(1_700_000_000)?;
        let thread_a = OperationAuthorizationScopeContext::default().with_thread_id("thread-a");
        let thread_b = OperationAuthorizationScopeContext::default().with_thread_id("thread-b");

        let single_use = OperationAuthorizationPermitDetails {
            pipeline_match: None,
            resource_grants: Vec::new(),
            granted_by: None,
            review_tx_id: None,
            delegatable: false,
            permit_id: OperationAuthorizationPermitDetails::new_permit_id(),
            operation: "example::InspectOp".to_owned(),
            granted_at: now,
            grant_timespan: Some(8.hours()),
            execution_timeout: None,
            max_uses: Some(1),
            scope: OperationAuthorizationScope::Thread("thread-a".to_owned()),
            argument_match: OperationAuthorizationArgumentMatch::AnyArguments,
            approved_subspace_snapshot: read_snapshot("example::InspectOp"),
            rule_id: None,
            note: Some("one-shot".to_owned()),
        };
        let expired = OperationAuthorizationPermitDetails {
            pipeline_match: None,
            resource_grants: Vec::new(),
            granted_by: None,
            review_tx_id: None,
            delegatable: false,
            permit_id: OperationAuthorizationPermitDetails::new_permit_id(),
            operation: "example::ExpiredOp".to_owned(),
            granted_at: now - 2.hours(),
            grant_timespan: Some(1.hour()),
            execution_timeout: None,
            max_uses: None,
            scope: OperationAuthorizationScope::Global,
            argument_match: OperationAuthorizationArgumentMatch::AnyArguments,
            approved_subspace_snapshot: read_snapshot("example::ExpiredOp"),
            rule_id: None,
            note: None,
        };
        let global_active = OperationAuthorizationPermitDetails {
            pipeline_match: None,
            resource_grants: Vec::new(),
            granted_by: None,
            review_tx_id: None,
            delegatable: false,
            permit_id: OperationAuthorizationPermitDetails::new_permit_id(),
            operation: "example::GlobalOp".to_owned(),
            granted_at: now,
            grant_timespan: None,
            execution_timeout: None,
            max_uses: None,
            scope: OperationAuthorizationScope::Global,
            argument_match: OperationAuthorizationArgumentMatch::AnyArguments,
            approved_subspace_snapshot: read_snapshot("example::GlobalOp"),
            rule_id: None,
            note: None,
        };
        log.record_decision(OperationAuthorizationDecisionResponse::permit(
            single_use.clone(),
        ))?;
        log.record_decision(OperationAuthorizationDecisionResponse::permit(expired))?;
        log.record_decision(OperationAuthorizationDecisionResponse::permit(
            global_active.clone(),
        ))?;

        let request = sample_request(
            "example::InspectOp",
            Some(read_snapshot("example::InspectOp")),
            thread_a.clone(),
        );
        // Repeated inspect calls never consume max_uses.
        for _ in 0..3 {
            assert!(matches!(
                log.inspect_at(&request, now)?,
                OperationAuthorizationDecision::Permit(_)
            ));
        }
        assert_eq!(log.usage_count(single_use.permit_id)?, 0);

        let active_a = log.active_permits_for_scope(&thread_a, now)?;
        assert_eq!(active_a.len(), 2);
        assert_eq!(active_a[0].0.permit_id, global_active.permit_id);
        assert_eq!(active_a[1].0.permit_id, single_use.permit_id);

        let active_b = log.active_permits_for_scope(&thread_b, now)?;
        assert_eq!(active_b.len(), 1);
        assert_eq!(active_b[0].0.permit_id, global_active.permit_id);

        // One real evaluate consumes the single use and removes it from active permits.
        assert!(matches!(
            log.evaluate_at(&request, now)?,
            OperationAuthorizationDecision::Permit(_)
        ));
        assert_eq!(log.usage_count(single_use.permit_id)?, 1);
        let active_a_after = log.active_permits_for_scope(&thread_a, now)?;
        assert_eq!(active_a_after.len(), 1);
        assert_eq!(active_a_after[0].0.permit_id, global_active.permit_id);

        // Revoking the global permit empties the active list.
        log.revoke_permit(global_active.permit_id, now, None)?;
        assert!(log.active_permits_for_scope(&thread_a, now)?.is_empty());
        Ok(())
    }

    #[test]
    fn enforces_three_tier_notebook_hierarchy_principal_separation_and_legacy_thread_reload()
    -> Result<()> {
        let dir = tempdir()?;
        let path = dir.path().join("hierarchy.ndjson");
        let now = base_time()?;
        let log = OperationAuthorizationDecisionLog::open(path.clone())?;

        // Human grant on Notebook A must NOT authorize Agent execution on Notebook A.
        let human_nb_a = sample_permit(
            "example::WriteOrg",
            now,
            OperationAuthorizationScope::Notebook {
                notebook_id: "nb-a".to_owned(),
                origin: ExecutionOrigin::User,
            },
            read_snapshot("example::WriteOrg"),
        );
        // Agent grant on AllNotebooks authorizes Agent on any notebook, never Human.
        let agent_all_nb = sample_permit(
            "example::ReadLogs",
            now,
            OperationAuthorizationScope::AllNotebooks(ExecutionOrigin::Agent),
            read_snapshot("example::ReadLogs"),
        );
        // Legacy Thread scope reloads as Notebook { notebook_id, origin: Agent }.
        let legacy_thread = sample_permit(
            "example::LegacyAgentOp",
            now,
            OperationAuthorizationScope::Thread("nb-a".to_owned()),
            read_snapshot("example::LegacyAgentOp"),
        );
        // Ephemeral cell run permit stays memory-only and principal-bound.
        let human_cell = sample_permit(
            "example::OneShotWrite",
            now,
            OperationAuthorizationScope::CellRun {
                notebook_id: "nb-a".to_owned(),
                run_id: "play-1".to_owned(),
                cell_id: "cell-9".to_owned(),
                origin: ExecutionOrigin::User,
            },
            read_snapshot("example::OneShotWrite"),
        );

        log.record_decision(OperationAuthorizationDecisionResponse::permit(human_nb_a))?;
        log.record_decision(OperationAuthorizationDecisionResponse::permit(agent_all_nb))?;
        log.record_review_batch(
            Uuid::new_v4(),
            &crate::CallerPrincipal::Human,
            [(
                sample_request(
                    &legacy_thread.operation,
                    Some(legacy_thread.approved_subspace_snapshot.clone()),
                    OperationAuthorizationScopeContext::default().with_thread_id("nb-a"),
                ),
                OperationAuthorizationDecisionResponse::permit(legacy_thread),
                vec![],
            )],
        )?;
        log.record_decision(OperationAuthorizationDecisionResponse::permit(human_cell))?;

        let mut nb_a_ctx = OperationAuthorizationScopeContext::default()
            .with_notebook_id("nb-a")
            .with_cell_id("cell-9");
        nb_a_ctx.cell_run_id = Some("play-1".to_owned());
        let nb_b_ctx = OperationAuthorizationScopeContext::default().with_notebook_id("nb-b");

        let mut user_write = sample_request(
            "example::WriteOrg",
            Some(read_snapshot("example::WriteOrg")),
            nb_a_ctx.clone(),
        );
        user_write.origin = ExecutionOrigin::User;
        assert!(matches!(
            log.inspect_at(&user_write, now)?,
            OperationAuthorizationDecision::Permit(_)
        ));

        let mut agent_write = user_write.clone();
        agent_write.origin = ExecutionOrigin::Agent;
        assert!(matches!(
            log.inspect_at(&agent_write, now)?,
            OperationAuthorizationDecision::Ask(_)
        ));

        let mut user_cell_req = sample_request(
            "example::OneShotWrite",
            Some(read_snapshot("example::OneShotWrite")),
            nb_a_ctx.clone(),
        );
        user_cell_req.origin = ExecutionOrigin::User;
        assert!(matches!(
            log.inspect_at(&user_cell_req, now)?,
            OperationAuthorizationDecision::Permit(_)
        ));
        let mut agent_cell_req = user_cell_req.clone();
        agent_cell_req.origin = ExecutionOrigin::Agent;
        assert!(matches!(
            log.inspect_at(&agent_cell_req, now)?,
            OperationAuthorizationDecision::Ask(_)
        ));

        // Reload from disk: persistent tiers survive, legacy Thread normalizes to Notebook(Agent), Cell is gone.
        let reloaded = OperationAuthorizationDecisionLog::open(path)?;
        let legacy_history = reloaded.history_for_operation("example::LegacyAgentOp")?;
        assert_eq!(legacy_history.len(), 1);
        let OperationAuthorizationDecisionResponse::Permit(reloaded_legacy) = &legacy_history[0]
        else {
            eyre::bail!("expected reloaded legacy permit");
        };
        assert_eq!(
            reloaded_legacy.scope,
            OperationAuthorizationScope::Notebook {
                notebook_id: "nb-a".to_owned(),
                origin: ExecutionOrigin::Agent,
            }
        );
        assert!(
            reloaded
                .history_for_operation("example::OneShotWrite")?
                .is_empty()
        );

        // AllNotebooks(Agent) matches Notebook B for Agent, but asks for Human.
        let agent_nb_b = sample_request(
            "example::ReadLogs",
            Some(read_snapshot("example::ReadLogs")),
            nb_b_ctx.clone(),
        );
        assert!(matches!(
            reloaded.inspect_at(&agent_nb_b, now)?,
            OperationAuthorizationDecision::Permit(_)
        ));
        let mut user_nb_b = agent_nb_b.clone();
        user_nb_b.origin = ExecutionOrigin::User;
        assert!(matches!(
            reloaded.inspect_at(&user_nb_b, now)?,
            OperationAuthorizationDecision::Ask(_)
        ));

        // Agent-scoped denial blocks Agent on Notebook B while leaving Human unaffected by it.
        reloaded.record_decision(OperationAuthorizationDecisionResponse::Deny(
            OperationAuthorizationDenyDetails {
                decided_at: now,
                operation: "example::ReadLogs".to_owned(),
                reason: "Blocked for agent on notebook B".to_owned(),
                scope: OperationAuthorizationScope::Notebook {
                    notebook_id: "nb-b".to_owned(),
                    origin: ExecutionOrigin::Agent,
                },
                rule_id: None,
                rule_definition: None,
            },
        ))?;
        assert!(matches!(
            reloaded.inspect_at(&agent_nb_b, now)?,
            OperationAuthorizationDecision::Deny(_)
        ));
        assert!(matches!(
            reloaded.inspect_at(&user_nb_b, now)?,
            OperationAuthorizationDecision::Ask(_)
        ));

        // active_decisions_for_notebook surfaces both principals cleanly.
        let decisions = reloaded.active_decisions_for_notebook("nb-a", now)?;
        assert_eq!(decisions.len(), 3);
        Ok(())
    }
}
