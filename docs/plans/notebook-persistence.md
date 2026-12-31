# Save notebook results and variables across restarts

- **Status** — Planned, implementation pending
- **Repository** — cloud-terrastodon
- **Updated** — 2026-12-31

Start with step 1. Mark each step complete with the paths changed and verification
results under its heading. The commands below are planned checks for new offline
tests. Use temporary directories and generated values throughout.

## Agreed behavior

- Give notebooks their own directories, independent of agent chat.
  Keep the append-only NDJSON definition, revision history and preferences at
  `%APPDATA%/cloud_terrastodon/config/notebooks/<guid>.ctnb`.
- Store optional results and variables at
  `%LOCALAPPDATA%/cloud_terrastodon/notebooks/<guid>.ctnb.data`,
  outside the execution cache. This supersedes placing data beside the definition.
  Use `notebooks/demo/<account-id>/` in both roots for demo accounts.
  A second machine starts without
  values even when it has the definition.
- Save no values by default. Offer **Save execution results** in the cell
  three-dot menu for one cell or the selection. Selecting all covers the whole
  notebook. Users choose which solicit cells to remember. No command classifier.
- Restore typed results and named variables without executing expressions,
  prompting, contacting services or granting permissions.

## Proposed variable behavior

Use **Save variable** in the Variables pane for notebook-level bindings such as
`checked-groups`. Capture the current value immediately and update it on subsequent
assignments. This works even if the producing cell's result is unsaved. Track
explicit choices by variable name in the definition.

Saving a cell also captures the named bindings it actually assigned on successful
execution. Record writes at execution time, including the origin of the current
binding, so enabling saving afterward needs no replay or source parsing. Show the
included names in the cell menu and distinguish inherited saving in Variables.
Exclude nested scopes, temporary variables and running jobs.

| Action | Expected local state |
| --- | --- |
| Save a solicit cell ending in `var set checked-groups` | Restore both its result and `checked-groups` |
| Save only `actual-members` | Restore the latest binding without its producing cell's preview |
| Overwrite a cell-saved name from an unsaved cell | Remove the old binding snapshot unless the name is explicitly saved |
| Edit or delete the producing cell, or disable its saving | Drop its saved result and inherited bindings. Keep independently saved names |
| Unset a variable | Remove its saved value, preventing an older assignment from resurfacing |
| Clear saved data | Keep live values and preferences. Wait for a fresh assignment or execution before saving again |

Store one current binding per name, tracking the last committed writer independently
of cell order. An explicit and inherited choice can share one value. Explain any
remaining inherited saving when the explicit choice is removed. Disabling saving
never clears live values. Show that data is local and may contain sensitive results.

## Implementation

### [ ] 1. Separate storage roots and migrate definitions

Extend `crates/shell/src/notebook_store.rs` and shared path resolution. Inject
both roots for tests. Audit extension checks, listing, watch, fork, restore and
delete. Treat `agent-chat/` as a migration source only. Under the roaming config
root, move `agent-chat/notebooks/<guid>.ndjson` to `notebooks/<guid>.ctnb`
and `agent-chat/demo/<account-id>/notebooks/<guid>.ndjson` to
`notebooks/demo/<account-id>/<guid>.ctnb`. Coordinate with existing writers,
preserve IDs and history, and leave unrelated chat files untouched. If source
and destination both exist, preserve both and report the conflict.
Fork definitions with fresh IDs
and no data. Delete associated local data on notebook deletion.

Run `cargo test -p cloud_terrastodon_shell --lib notebook_store::tests`.
Verify repeatable migration, revision replay, torn-tail handling, demo isolation,
watch continuity and opening a definition with no local data. Verify a fresh
notebook creates no `agent-chat/` directory and migrated notebooks still open
with the legacy directory absent.

### [ ] 2. Round-trip typed values independently of presentation

Define a versioned Facet JSON document with notebook ID, a `cells` map keyed by
cell ID and a `variables` map keyed by name. Include source digest, execution
identity and binding ownership as applicable. Share payloads by reference when
a result and a variable are the same value. Prune unreachable payloads.

Prove a stable type identifier and registered decoder can rebuild a usable
`CliOutput` before wiring up the UI. Inspect `shell_projection.rs`,
`shell_pipeline_shape.rs` and `shell_mapped_entry.rs`. Persist only visible
projected fields and the metadata needed to reconstruct their types. Exclude
hidden source rows, execution contexts, credentials held by the runtime and
live stream handles. Report unsupported values individually. Never silently
restore a typed binding as generic JSON.

Run `cargo test -p cloud_terrastodon_shell --lib notebook_persistence`.
Verify fresh-session selection, mapped entries, empty typed lists, optional
fields and projected Entra IDs through downstream commands and shape inspection.
Check that an unselected sentinel field never appears in the file.

### [ ] 3. Integrate policy, writes and restore

Extend notebook events and snapshot replay with default-off preferences.
Use `shell_variables.rs` and `notebook_session_outputs.rs` to capture committed
values. Integrate with `crates/ui_egui/src/notebook_workspace.rs` and
`notebook_registry.rs` before previews initialize. Keep persistence independent
of disclosure, trust and automatic evaluation. A restored result is a snapshot,
never evidence of a new execution.

Serialize changes off the UI thread. Coordinate writers, reject stale updates,
atomically replace the data file and flush pending changes on close. Check the
current policy, notebook identity and source before restore. Ignore incompatible
entries with a visible warning. Preserve an unreadable file for recovery and
report failed writes. Avoid restoring deleted data after undo or revision restore.

Run `cargo test -p cloud_terrastodon_shell --lib notebook_persistence`.
Exercise every row in the table, reverse execution order, delayed writes,
failed runs, interrupted saves, corrupt data, stale revisions and two notebooks
with the same variable name. Confirm no payload leaks into the roaming log.

### [ ] 4. Expose controls and verify restart behavior

Update `notebook_cell/notebook_cell_controls.rs`, `notebook_cell_selection.rs`
and `notebook_variable_details.rs` under `crates/ui_egui/src`. Support mixed
selections, save status, per-item clearing and clearing all local notebook data.
Expose equivalent policy, inspection and clearing operations through the existing
notebook CLI using shared shell logic. Keep saved values subject to the existing
disclosure checks. Document locations, migration, privacy and reset behavior.

Run `cargo test -p cloud_terrastodon_ui_egui --lib notebook_persistence`
and `./check-all.ps1`. In an isolated offline workspace, save two selected
cells and one independent variable, close the app and reopen. Verify Rich,
Facet Pretty, Result shape and a downstream `var show` pipeline. Confirm
unsaved values stay absent, no prompt runs, cache clearing leaves saved data
intact and a second empty local root opens cleanly. Finish when these checks
and the earlier steps pass. Cloud sync, cross-device value transfer and saving
every historical execution are outside this plan.
