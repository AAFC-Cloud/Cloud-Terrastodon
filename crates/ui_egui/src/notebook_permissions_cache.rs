use crate::notebook_permissions_filter::NotebookPermissionsFilter;
use crate::notebook_permissions_row::NotebookPermissionsRow;
use crate::notebook_permissions_sort::NotebookPermissionsSort;
use cloud_terrastodon_execution::OperationAuthorizationDecisionLog;
use cloud_terrastodon_execution::OperationAuthorizationPermitDetails;
use cloud_terrastodon_shell::CommandProfile;
use cloud_terrastodon_shell::CommandProfileId;
use cloud_terrastodon_shell::NotebookId;
use eyre::Result;
use jiff::Timestamp;
use std::sync::Arc;
use teamy_cancellation::CancellationScope;

/// Per-workspace cache for the Notebook Permissions blade.
///
/// The base row set is invalidated by profile changes, decision-log revisions,
/// and timed permit expiry. The visible index projection is invalidated by the
/// base row set or by search, filter, and sort changes, so idle frames and
/// window resizes reuse both without rebuilding the catalogue evaluation.
#[derive(Clone, Default)]
pub(crate) struct NotebookPermissionsCache {
    rows: Arc<[NotebookPermissionsRow]>,
    visible_indices: Arc<[usize]>,
    pub running: Vec<OperationAuthorizationPermitDetails>,
    rules_generation: u64,
    human_profile_id: Option<CommandProfileId>,
    agent_profile_id: Option<CommandProfileId>,
    log_revision: u64,
    pub next_expiry: Option<Timestamp>,
    rows_generation: u64,
    search: String,
    write_only: bool,
    filter: NotebookPermissionsFilter,
    sort: NotebookPermissionsSort,
    visible_projection_valid: bool,
}

impl NotebookPermissionsCache {
    /// Refresh the cached rows and visible indices for `notebook_id`.
    ///
    /// Rebuilds base rows only when the profile selection, decision-log revision,
    /// or a timed permit expiry changed. Recomputes the filtered and sorted index
    /// projection only when the base rows were rebuilt or a filter or sort changed.
    #[expect(
        clippy::too_many_arguments,
        reason = "The cache refresh takes the explicit Notebook scope, profiles, log, filters, and sort it keys on"
    )]
    pub fn refresh(
        &mut self,
        notebook_id: NotebookId,
        human_profile: &CommandProfile,
        agent_profile: &CommandProfile,
        decision_log: &OperationAuthorizationDecisionLog,
        rules_generation: u64,
        now: Timestamp,
        scope: &CancellationScope,
        search: &str,
        write_only: bool,
        filter: NotebookPermissionsFilter,
        sort: NotebookPermissionsSort,
    ) -> Result<()> {
        // Even revision() can acquire a file lock. This whole refresh runs
        // on a blocking worker, including the running-jobs menu.
        let log_revision = decision_log.revision();
        let running = decision_log.running_permits_for_notebook(&notebook_id.to_string())?;
        let expiry_elapsed = self.next_expiry.is_some_and(|expiry| now >= expiry);
        let human_profile_id = &human_profile.id;
        let agent_profile_id = &agent_profile.id;
        let base_changed = self.human_profile_id.as_ref() != Some(human_profile_id)
            || self.agent_profile_id.as_ref() != Some(agent_profile_id)
            || self.log_revision != log_revision
            || self.rules_generation != rules_generation
            || self.running != running
            || expiry_elapsed;
        if base_changed {
            let rows = NotebookPermissionsRow::build_rows(
                notebook_id,
                human_profile,
                agent_profile,
                decision_log,
                now,
                scope,
            )?;
            self.next_expiry =
                decision_log.earliest_active_expiry_for_notebook(&notebook_id.to_string(), now)?;
            self.rows = rows.into();
            self.running = running;
            self.rules_generation = rules_generation;
            self.human_profile_id = Some(human_profile_id.clone());
            self.agent_profile_id = Some(agent_profile_id.clone());
            self.log_revision = log_revision;
            self.rows_generation = self.rows_generation.saturating_add(1);
            self.visible_projection_valid = false;
        }

        if !self.visible_projection_valid
            || self.search != search
            || self.write_only != write_only
            || self.filter != filter
            || self.sort != sort
        {
            self.rebuild_visible_indices(search, write_only, filter, sort);
        }
        Ok(())
    }

    /// Total number of cached base rows.
    pub fn total_rows(&self) -> usize {
        self.rows.len()
    }

    /// Indices into [`Self::row`] for the currently filtered and sorted view.
    pub fn visible_rows(&self) -> &[usize] {
        &self.visible_indices
    }

    /// Look up a cached base row by its index.
    pub fn row(&self, index: usize) -> Option<&NotebookPermissionsRow> {
        self.rows.get(index)
    }

    fn rebuild_visible_indices(
        &mut self,
        search: &str,
        write_only: bool,
        filter: NotebookPermissionsFilter,
        sort: NotebookPermissionsSort,
    ) {
        let query = search.trim().to_ascii_lowercase();
        let mut visible_indices: Vec<usize> = self
            .rows
            .iter()
            .enumerate()
            .filter(|(_, row)| {
                if write_only && !row.is_write {
                    return false;
                }
                if !filter.includes(row) {
                    return false;
                }
                if query.is_empty() {
                    return true;
                }
                row.display_name.to_ascii_lowercase().contains(&query)
                    || row.command_name.to_ascii_lowercase().contains(&query)
                    || row.description.to_ascii_lowercase().contains(&query)
                    || row.source_label.to_ascii_lowercase().contains(&query)
                    || row.principal.label().to_ascii_lowercase().contains(&query)
                    || row.effect_label.to_ascii_lowercase().contains(&query)
                    || row.status_label.to_ascii_lowercase().contains(&query)
            })
            .map(|(index, _)| index)
            .collect();
        visible_indices.sort_by(|&left, &right| self.rows[left].compare(&self.rows[right], sort));

        self.visible_indices = visible_indices.into();
        self.search = search.to_owned();
        self.write_only = write_only;
        self.filter = filter;
        self.sort = sort;
        self.visible_projection_valid = true;
    }
}

#[cfg(test)]
mod tests {
    use super::NotebookPermissionsCache;
    use crate::notebook_permissions_filter::NotebookPermissionsFilter;
    use crate::notebook_permissions_sort::NotebookPermissionsSort;
    use crate::notebook_permissions_sort_column::NotebookPermissionsSortColumn;
    use cloud_terrastodon_azure::uuid::Uuid;
    use cloud_terrastodon_execution::ExecutionOrigin;
    use cloud_terrastodon_execution::OperationAuthorizationArgumentMatch;
    use cloud_terrastodon_execution::OperationAuthorizationDecisionLog;
    use cloud_terrastodon_execution::OperationAuthorizationDecisionResponse;
    use cloud_terrastodon_execution::OperationAuthorizationPermitDetails;
    use cloud_terrastodon_execution::OperationAuthorizationScope;
    use cloud_terrastodon_registry::TransitiveActionSubspaceSnapshot;
    use cloud_terrastodon_shell::CommandProfile;
    use cloud_terrastodon_shell::CommandProfileId;
    use cloud_terrastodon_shell::NotebookId;
    use eyre::Result;
    use jiff::Span;
    use jiff::Timestamp;
    use jiff::ToSpan;
    use teamy_cancellation::CancellationToken;

    fn record_notebook_permit(
        log: &OperationAuthorizationDecisionLog,
        notebook_id: NotebookId,
        now: Timestamp,
        grant_timespan: Option<Span>,
    ) -> Result<Uuid> {
        let operation = "example::CachedNotebookOperation".to_owned();
        let permit_id = OperationAuthorizationPermitDetails::new_permit_id();
        log.record_decision(OperationAuthorizationDecisionResponse::permit(
            OperationAuthorizationPermitDetails {
                pipeline_match: None,
                resource_grants: Vec::new(),
                granted_by: None,
                review_tx_id: None,
                delegatable: false,
                permit_id,
                operation: operation.clone(),
                granted_at: now,
                grant_timespan,
                execution_timeout: None,
                max_uses: None,
                scope: OperationAuthorizationScope::Notebook {
                    notebook_id: notebook_id.to_string(),
                    origin: ExecutionOrigin::User,
                },
                argument_match: OperationAuthorizationArgumentMatch::AnyArguments,
                approved_subspace_snapshot: TransitiveActionSubspaceSnapshot {
                    operation,
                    subspace: "default".to_owned(),
                    direct_effects: Vec::new(),
                    children: Vec::new(),
                },
                rule_id: None,
                note: None,
            },
        ))?;
        Ok(permit_id)
    }

    #[test]
    fn repeated_refresh_reuses_rows_and_visible_indices() -> Result<()> {
        let notebook_id = NotebookId::new();
        let human_profile_id = CommandProfile::default();
        let agent_profile_id = CommandProfile::default();
        let decision_log = OperationAuthorizationDecisionLog::in_memory();
        let now = Timestamp::now();
        let mut cache = NotebookPermissionsCache::default();

        CancellationToken::new().with_scope(|scope| {
            let scope = &scope;
            cache.refresh(
                notebook_id,
                &human_profile_id,
                &agent_profile_id,
                &decision_log,
                0,
                now,
                scope,
                "",
                false,
                NotebookPermissionsFilter::All,
                NotebookPermissionsSort::default(),
            )?;
            let generation = cache.rows_generation;
            let visible = cache.visible_indices.clone();
            let total = cache.total_rows();

            cache.refresh(
                notebook_id,
                &human_profile_id,
                &agent_profile_id,
                &decision_log,
                0,
                now,
                scope,
                "",
                false,
                NotebookPermissionsFilter::All,
                NotebookPermissionsSort::default(),
            )?;

            assert_eq!(cache.rows_generation, generation);
            assert_eq!(cache.visible_indices, visible);
            assert_eq!(cache.total_rows(), total);
            assert!(total > 0);
            eyre::Ok(())
        })
    }

    #[test]
    fn decision_log_revision_rebuilds_rows() -> Result<()> {
        let notebook_id = NotebookId::new();
        let human_profile_id = CommandProfile::default();
        let agent_profile_id = CommandProfile::default();
        let decision_log = OperationAuthorizationDecisionLog::in_memory();
        let now = Timestamp::now();
        let mut cache = NotebookPermissionsCache::default();

        CancellationToken::new().with_scope(|scope| {
            let scope = &scope;
            cache.refresh(
                notebook_id,
                &human_profile_id,
                &agent_profile_id,
                &decision_log,
                0,
                now,
                scope,
                "",
                false,
                NotebookPermissionsFilter::All,
                NotebookPermissionsSort::default(),
            )?;
            let initial_generation = cache.rows_generation;
            assert_eq!(decision_log.revision(), 0);

            let permit_id = record_notebook_permit(&decision_log, notebook_id, now, None)
                .expect("record permit");
            assert_eq!(decision_log.revision(), 1);
            cache.refresh(
                notebook_id,
                &human_profile_id,
                &agent_profile_id,
                &decision_log,
                0,
                now,
                scope,
                "",
                false,
                NotebookPermissionsFilter::All,
                NotebookPermissionsSort::default(),
            )?;
            assert_eq!(cache.rows_generation, initial_generation + 1);
            cache.refresh(
                notebook_id,
                &human_profile_id,
                &agent_profile_id,
                &decision_log,
                0,
                now,
                scope,
                "",
                false,
                NotebookPermissionsFilter::SavedGrants,
                NotebookPermissionsSort::default(),
            )?;
            assert_eq!(cache.visible_indices.len(), 1);
            let grant = &cache.rows[cache.visible_indices[0]];
            assert_eq!(grant.permit_id, Some(permit_id));
            assert!(grant.source_label.contains("Any arguments"));
            assert_eq!(cache.rows_generation, initial_generation + 1);

            decision_log
                .revoke_permit(permit_id, now, Some("test revoke".to_owned()))
                .expect("revoke permit");
            assert_eq!(decision_log.revision(), 2);
            cache.refresh(
                notebook_id,
                &human_profile_id,
                &agent_profile_id,
                &decision_log,
                0,
                now,
                scope,
                "",
                false,
                NotebookPermissionsFilter::SavedGrants,
                NotebookPermissionsSort::default(),
            )?;
            assert!(cache.visible_indices.is_empty());
            assert_eq!(cache.rows_generation, initial_generation + 2);
            eyre::Ok(())
        })
    }

    #[test]
    fn profile_change_rebuilds_rows() -> Result<()> {
        let notebook_id = NotebookId::new();
        let human_profile_id = CommandProfile::default();
        let mut agent_profile_id = CommandProfile::default();
        let decision_log = OperationAuthorizationDecisionLog::in_memory();
        let now = Timestamp::now();
        let mut cache = NotebookPermissionsCache::default();

        CancellationToken::new().with_scope(|scope| {
            let scope = &scope;
            cache.refresh(
                notebook_id,
                &human_profile_id,
                &agent_profile_id,
                &decision_log,
                0,
                now,
                scope,
                "",
                false,
                NotebookPermissionsFilter::All,
                NotebookPermissionsSort::default(),
            )?;
            let initial_generation = cache.rows_generation;

            agent_profile_id.id = CommandProfileId::new("different")?;
            cache.refresh(
                notebook_id,
                &human_profile_id,
                &agent_profile_id,
                &decision_log,
                0,
                now,
                scope,
                "",
                false,
                NotebookPermissionsFilter::All,
                NotebookPermissionsSort::default(),
            )?;
            assert_eq!(cache.rows_generation, initial_generation + 1);
            eyre::Ok(())
        })
    }

    #[test]
    fn filter_and_sort_changes_update_visible_indices_without_rebuilding_rows() -> Result<()> {
        let notebook_id = NotebookId::new();
        let human_profile_id = CommandProfile::default();
        let agent_profile_id = CommandProfile::default();
        let decision_log = OperationAuthorizationDecisionLog::in_memory();
        let now = Timestamp::now();
        let mut cache = NotebookPermissionsCache::default();

        CancellationToken::new().with_scope(|scope| {
            let scope = &scope;
            cache.refresh(
                notebook_id,
                &human_profile_id,
                &agent_profile_id,
                &decision_log,
                0,
                now,
                scope,
                "",
                false,
                NotebookPermissionsFilter::All,
                NotebookPermissionsSort::default(),
            )?;
            let generation = cache.rows_generation;
            let unfiltered = cache.visible_indices.clone();

            cache.refresh(
                notebook_id,
                &human_profile_id,
                &agent_profile_id,
                &decision_log,
                0,
                now,
                scope,
                "zzzz-no-such-command",
                false,
                NotebookPermissionsFilter::All,
                NotebookPermissionsSort::default(),
            )?;
            assert_eq!(cache.rows_generation, generation);
            assert!(cache.visible_indices.is_empty());
            assert_ne!(cache.visible_indices, unfiltered);

            cache.refresh(
                notebook_id,
                &human_profile_id,
                &agent_profile_id,
                &decision_log,
                0,
                now,
                scope,
                "",
                true,
                NotebookPermissionsFilter::All,
                NotebookPermissionsSort::default(),
            )?;
            assert_eq!(cache.rows_generation, generation);
            assert!(
                cache
                    .visible_indices
                    .iter()
                    .all(|&index| cache.rows[index].is_write)
            );

            cache.refresh(
                notebook_id,
                &human_profile_id,
                &agent_profile_id,
                &decision_log,
                0,
                now,
                scope,
                "",
                false,
                NotebookPermissionsFilter::Granted,
                NotebookPermissionsSort::default(),
            )?;
            assert_eq!(cache.rows_generation, generation);
            assert!(
                cache
                    .visible_indices
                    .iter()
                    .all(|&index| cache.rows[index].granted)
            );

            let sort = NotebookPermissionsSort {
                column: NotebookPermissionsSortColumn::Command,
                ascending: false,
            };
            cache.refresh(
                notebook_id,
                &human_profile_id,
                &agent_profile_id,
                &decision_log,
                0,
                now,
                scope,
                "",
                false,
                NotebookPermissionsFilter::All,
                sort,
            )?;
            assert_eq!(cache.rows_generation, generation);
            assert_eq!(cache.sort, sort);
            eyre::Ok(())
        })
    }

    #[test]
    fn timed_permit_expiry_rebuilds_rows() -> Result<()> {
        let notebook_id = NotebookId::new();
        let human_profile_id = CommandProfile::default();
        let agent_profile_id = CommandProfile::default();
        let decision_log = OperationAuthorizationDecisionLog::in_memory();
        let now = Timestamp::now();
        let mut cache = NotebookPermissionsCache::default();

        CancellationToken::new().with_scope(|scope| {
            let scope = &scope;
            record_notebook_permit(&decision_log, notebook_id, now, Some(1.hour()))
                .expect("record timed permit");
            cache.refresh(
                notebook_id,
                &human_profile_id,
                &agent_profile_id,
                &decision_log,
                0,
                now,
                scope,
                "",
                false,
                NotebookPermissionsFilter::All,
                NotebookPermissionsSort::default(),
            )?;
            let generation = cache.rows_generation;
            let expiry = cache.next_expiry.expect("timed permit expiry");
            assert!(expiry > now);

            cache.refresh(
                notebook_id,
                &human_profile_id,
                &agent_profile_id,
                &decision_log,
                0,
                now,
                scope,
                "",
                false,
                NotebookPermissionsFilter::All,
                NotebookPermissionsSort::default(),
            )?;
            assert_eq!(cache.rows_generation, generation);

            cache.refresh(
                notebook_id,
                &human_profile_id,
                &agent_profile_id,
                &decision_log,
                0,
                expiry,
                scope,
                "",
                false,
                NotebookPermissionsFilter::All,
                NotebookPermissionsSort::default(),
            )?;
            assert_eq!(cache.rows_generation, generation + 1);
            assert!(cache.next_expiry.is_none());
            eyre::Ok(())
        })
    }
}
