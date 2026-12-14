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
use crate::operation_authorization_decision_log_state::OperationAuthorizationDecisionLogState;
use eyre::Context;
use eyre::Result;
use eyre::eyre;
use jiff::Timestamp;
use std::fs;
use std::fs::File;
use std::fs::OpenOptions;
use std::io::BufRead;
use std::io::BufReader;
use std::io::ErrorKind;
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
    /// Share transient grants and their usage counters across reviews in this
    /// process. Each open also incorporates decisions appended by other hosts.
    /// Plain open remains an independent view of just the persistent entries.
    pub fn open_shared(path: PathBuf) -> Result<Self> {
        use std::collections::HashMap;
        use std::sync::LazyLock;
        static SESSIONS: LazyLock<Mutex<HashMap<PathBuf, OperationAuthorizationDecisionLog>>> =
            LazyLock::new(Default::default);
        let mut logs = SESSIONS
            .lock()
            .map_err(|_| eyre!("Decision log sessions unavailable"))?;
        let Some(log) = logs.get(&path).cloned() else {
            let log = Self::open(path.clone())?;
            logs.insert(path, log.clone());
            return Ok(log);
        };
        drop(logs);
        let mut state = log.lock_state()?;
        let disk = Self::open(path)?;
        let fresh = disk.lock_state()?;
        let mut events = fresh.entries.iter();
        for entry in &state.entries {
            let persisted = match entry {
                OperationAuthorizationDecisionLogEntry::DecisionRecorded(response) => {
                    response.is_persistent()
                }
                OperationAuthorizationDecisionLogEntry::PermitUsed { permit_id, .. }
                | OperationAuthorizationDecisionLogEntry::PermitRevoked { permit_id, .. } => {
                    state.is_permit_persistent(*permit_id)
                }
            };
            if persisted {
                eyre::ensure!(
                    events.next() == Some(&Self::normalize_loaded_entry(entry.clone())),
                    "Authorization history changed outside the append-only log. Reopen the host before reviewing another command."
                );
            }
        }
        for entry in events {
            state.apply_entry(entry.clone());
        }
        drop(state);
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
    /// If the file does not yet exist, starts empty and creates parent
    /// directories lazily when the first persistent entry is written. Blank
    /// lines are ignored; malformed lines or I/O errors fail fast with context.
    pub fn open(path: PathBuf) -> Result<Self> {
        let mut state = OperationAuthorizationDecisionLogState::default();
        match File::open(&path) {
            Ok(file) => {
                let reader = BufReader::new(file);
                for (index, line) in reader.lines().enumerate() {
                    let line_number = index + 1;
                    let line = line.wrap_err_with(|| {
                        format!(
                            "reading line {line_number} of operation authorization decision log `{}`",
                            path.display()
                        )
                    })?;
                    let trimmed = line.trim();
                    if trimmed.is_empty() {
                        continue;
                    }
                    let entry: OperationAuthorizationDecisionLogEntry =
                        facet_json::from_str(trimmed).wrap_err_with(|| {
                            format!(
                                "parsing line {line_number} of operation authorization decision log `{}`",
                                path.display()
                            )
                        })?;
                    state.apply_entry(Self::normalize_loaded_entry(entry));
                }
            }
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => {
                return Err(error).wrap_err_with(|| {
                    format!(
                        "opening operation authorization decision log `{}`",
                        path.display()
                    )
                });
            }
        }

        Ok(Self {
            state: Arc::new(Mutex::new(state)),
            path: Some(path),
            job: None,
        })
    }

    /// Attach the cancellation scope of one job to its policy. The index only
    /// keeps weak references, so completed work cannot be kept alive by grants.
    pub fn for_job(&self, scope: &CancellationScope) -> Self {
        Self {
            job: Some(Arc::new(scope.clone())),
            ..self.clone()
        }
    }

    /// Record a new permit or denial decision.
    ///
    /// Persists the entry to disk only when a backing file is configured and
    /// `response.is_persistent()` is true.
    pub fn record_decision(&self, response: OperationAuthorizationDecisionResponse) -> Result<()> {
        let persist = response.is_persistent();
        let mut state = self.lock_state()?;
        self.append_entry_locked(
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
        let persist = state.is_permit_persistent(permit_id);
        self.append_entry_locked(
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
        let persist = state.is_permit_persistent(permit_id);
        self.append_entry_locked(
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
        self.lock_state()
            .map_or(0, |state| state.entries.len() as u64)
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
        let state = self.lock_state()?;
        Ok(state.permit_uses.get(&permit_id).copied().unwrap_or(0))
    }

    /// Return all recorded decisions for `operation` in chronological order.
    pub fn history_for_operation(
        &self,
        operation: &str,
    ) -> Result<Vec<OperationAuthorizationDecisionResponse>> {
        let state = self.lock_state()?;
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
        let state = self.lock_state()?;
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
        let state = self.lock_state()?;
        self.evaluate_locked(&state, request, now, false)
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
        let state = self.lock_state()?;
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
        let state = self.lock_state()?;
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
        entry: OperationAuthorizationDecisionLogEntry,
    ) -> OperationAuthorizationDecisionLogEntry {
        match entry {
            OperationAuthorizationDecisionLogEntry::DecisionRecorded(
                OperationAuthorizationDecisionResponse::Permit(mut permit),
            ) => {
                permit.scope = permit.scope.normalize_legacy();
                OperationAuthorizationDecisionLogEntry::DecisionRecorded(
                    OperationAuthorizationDecisionResponse::Permit(permit),
                )
            }
            OperationAuthorizationDecisionLogEntry::DecisionRecorded(
                OperationAuthorizationDecisionResponse::Deny(mut deny),
            ) => {
                deny.scope = deny.scope.normalize_legacy();
                OperationAuthorizationDecisionLogEntry::DecisionRecorded(
                    OperationAuthorizationDecisionResponse::Deny(deny),
                )
            }
            other => other,
        }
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
        let decision = self.evaluate_locked(&state, request, now, confirmation_only)?;
        if !consume {
            return Ok(decision);
        }
        if let OperationAuthorizationDecision::Permit(permit) = &decision {
            if self.already_charged(request, permit.permit_id) {
                return Ok(decision);
            }
            let persist = permit.scope.is_persistent();
            self.append_entry_locked(
                &mut state,
                OperationAuthorizationDecisionLogEntry::PermitUsed {
                    permit_id: permit.permit_id,
                    used_at: now,
                    operation: request.operation.clone(),
                },
                persist,
            )?;
            let _ = CHARGED.try_with(|(key, charges)| {
                if std::ptr::from_ref(request).addr() != *key {
                    return;
                }
                charges
                    .borrow_mut()
                    .push((self.state.clone(), permit.permit_id));
            });
            if let Some(job) = &self.job {
                let jobs = state.running.entry(permit.permit_id).or_default();
                jobs.retain(|job| job.strong_count() > 0);
                let weak = Arc::downgrade(job);
                if !jobs.iter().any(|active| active.ptr_eq(&weak)) {
                    jobs.push(weak);
                }
            }
        }
        Ok(decision)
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
    ) -> Result<OperationAuthorizationDecision> {
        if let Some(decisions) = state.decisions_by_operation.get(&request.operation) {
            for decision in decisions.iter().rev() {
                if let OperationAuthorizationDecisionResponse::Deny(deny) = decision
                    && deny
                        .scope
                        .matches_for_origin(request.origin, &request.scope_context)
                {
                    return Ok(OperationAuthorizationDecision::Deny(deny.clone()));
                }
            }
        }

        if request.parent_permit.is_some() {
            return Ok(OperationAuthorizationDecision::Abstain);
        }

        let mut granted_permit: Option<OperationAuthorizationPermitDetails> = None;
        let mut stale_permit: Option<OperationAuthorizationStalePermit> = None;
        let mut inactive_reason: Option<String> = None;

        if let Some(decisions) = state.decisions_by_operation.get(&request.operation) {
            for decision in decisions.iter().rev() {
                let OperationAuthorizationDecisionResponse::Permit(permit) = decision else {
                    continue;
                };
                if confirmation_only
                    && !(matches!(
                        permit.scope,
                        crate::OperationAuthorizationScope::CellRun { .. }
                    ) && permit.max_uses == Some(1))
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
                            granted_permit = Some((**permit).clone());
                            break;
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

        if let Some(granted) = granted_permit {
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
            },
        ))
    }

    fn lock_state(&self) -> Result<MutexGuard<'_, OperationAuthorizationDecisionLogState>> {
        self.state
            .lock()
            .map_err(|_| eyre!("operation authorization decision log lock was poisoned"))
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
        &self,
        state: &mut OperationAuthorizationDecisionLogState,
        entry: OperationAuthorizationDecisionLogEntry,
        persist: bool,
    ) -> Result<()> {
        if persist && let Some(path) = &self.path {
            if let Some(parent) = path.parent()
                && !parent.as_os_str().is_empty()
            {
                fs::create_dir_all(parent).wrap_err_with(|| {
                    format!(
                        "creating parent directory `{}` for operation authorization decision log",
                        parent.display()
                    )
                })?;
            }
            let encoded = facet_json::to_string(&entry)
                .wrap_err("encoding operation authorization decision log entry as JSON")?;
            let mut file = OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)
                .wrap_err_with(|| {
                    format!(
                        "opening operation authorization decision log `{}` for append",
                        path.display()
                    )
                })?;
            file.write_all(encoded.as_bytes()).wrap_err_with(|| {
                format!(
                    "writing entry to operation authorization decision log `{}`",
                    path.display()
                )
            })?;
            file.write_all(b"\n").wrap_err_with(|| {
                format!(
                    "writing newline to operation authorization decision log `{}`",
                    path.display()
                )
            })?;
            file.flush().wrap_err_with(|| {
                format!(
                    "flushing operation authorization decision log `{}`",
                    path.display()
                )
            })?;
        }
        state.apply_entry(entry);
        Ok(())
    }
}

impl OperationAuthorizationPolicy for OperationAuthorizationDecisionLog {
    fn inspect<'a>(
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
        log.record_decision(OperationAuthorizationDecisionResponse::permit(
            legacy_thread,
        ))?;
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
