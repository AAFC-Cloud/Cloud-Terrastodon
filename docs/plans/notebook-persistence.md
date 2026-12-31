# Save notebook results and variables across restarts

- **Status** — Offline storage and typed value checks passed. Cross-process and desktop checks remain open.
- **Repository** — cloud-terrastodon
- **Updated** — 2026-12-31

Use temporary directories, isolated profiles and generated values throughout.
Keep verification evidence under the corresponding step.

## Agreed behavior

- Give notebooks their own directories, independent of agent chat.
  Keep the append-only NDJSON definition, revision history and preferences at
  `%APPDATA%/cloud_terrastodon/data/notebooks/<guid>.ctnb`.
- Store optional results and variables at
  `%LOCALAPPDATA%/cloud_terrastodon/notebooks/<guid>.ctnb.data`,
  outside the execution cache. This supersedes placing data beside the definition.
  Use `notebooks/demo/<account-id>/` in both roots for demo accounts.
  A second machine starts without values even when it has the definition.
- Save no values by default. Offer **Save execution results** in the cell
  three-dot menu for one cell or the selection. Selecting all covers the whole
  notebook. Users choose which solicit cells to remember. No command classifier.
- Restore typed results and named variables without executing expressions,
  prompting, contacting services or granting permissions.

## Proposed variable behavior and review decisions

Use **Save variable** in the Variables pane for notebook-level bindings such as
`checked-groups`. Capture the current value immediately and update it on subsequent
assignments. This works even if the producing cell's result is unsaved. Track
explicit choices by variable name in the definition.

Saving a cell also captures the named bindings it actually assigned on successful
execution. Record writes at execution time, including the origin of the current
binding, so enabling saving afterward needs no replay or source parsing. Show the
included names in the cell menu and distinguish inherited saving in Variables.
Exclude nested scopes and running jobs. Mark generated temporary bindings in
`ShellVariables` explicitly. Skip them by default, but let **Save variable**
promote one to a named binding. A user-defined `temp1` is already named.
Reserve restored names when allocating the next temporary.

| Action | Expected local state |
| --- | --- |
| Save a solicit cell ending in `var set checked-groups` | Restore both its result and `checked-groups` |
| Save only `actual-members` | Restore the latest binding without its producing cell's preview |
| Overwrite a cell-saved name from an unsaved cell | Remove the old binding snapshot unless the name is explicitly saved |
| Edit or delete the producing cell, or disable its saving | Drop its saved result and inherited bindings. Keep independently saved names |
| Rename a variable | Move its current value, explicit preference and writer association together. Reject name collisions and remove the old key |
| Run `var unset` or click **Remove** | Delete the live binding, local snapshot and writer association. Keep the explicit **Save variable** preference so the next assignment is saved |
| A saved cell fails on rerun | Invalidate its prior result and inherited snapshots. Discard partial assignments and keep independently saved committed bindings |
| Clear saved data | Keep live values and preferences. Wait for a fresh assignment or execution before saving again |

Store one current binding per name, tracking the last committed writer independently
of cell order. An explicit and inherited choice can share one value. Explain any
remaining inherited saving when the explicit choice is removed. Disabling saving
never clears live values. Only toggling **Save variable** off (or its CLI
equivalent) opts a name out of explicit saving. Unsetting a name never appends
a preference change to the roaming log or revives an earlier writer.
Show that data is local and may contain sensitive results.

## Implementation

Use the checkout's AGENTS.md and configured Cargo target. Keep each production
type in its own file. Use Facet, Jiff timestamps, explicit format version checks
and debug unknown-field checks for owned wire records. Use normal profile path
resolution, including redirected directories. Preserve actionable diagnostics
with entry context without logging payloads. Do not impose arbitrary count or
size cutoffs.

### [x] 1. Separate storage roots

Notebook definitions live under roaming `data/notebooks`. Chat history lives
under roaming `data/agent-chat/chats`. Demo accounts use
`data/notebooks/demo/<account-id>` and `data/agent-chat/demo/<account-id>/chats`.
Approval settings stay in config. This is a clean cutover. Neither store
searches old paths or converts earlier formats.

Fork definitions with fresh notebook IDs and no data. Delete associated local
data on notebook deletion.

- Resolve both roots centrally. Remove the hardcoded agent-chat path in
  `AgentApprovalStore::notebook_store()`. Audit notebook CLI commands, cell run,
  safety profiles, `NotebookRegistry` and durable chat inventory cache keys.
  Pass isolated roots through test constructors without falling back to AppData.
- In `crates/pathing/src/lib.rs`, add a dedicated local root using the exact
  Windows layout above. Avoid the roaming `DATA_DIR` and an extra `data/` segment.
  Use `profile_path` for both roots so `CLOUD_TERRASTODON_PROFILE` redirects
  them to separate `data/notebooks` and `local/notebooks` subdirectories.
  Make `AppDir::ok_to_clean()` an explicit allowlist of existing cleanup targets.
  Verify interactive and CLI cleanup cannot reach either notebook root.
- Share the journal lock among readers. Writers take that journal exclusively
  and share one machine-local deletion lock. Deletion takes the local lock
  exclusively so it can close the journal before removing it on Windows.
  Bound sharing retries on deletion and atomic data replacement. Reading a
  notebook creates no lock files in either root.
- The durable chat inventory uses the chat store directory for its cache key.
  A pathing test checks the cleanup allowlist against all durable roots.

Run `cargo test -p cloud_terrastodon_shell --lib notebook_store::tests`.
Verify revision replay, torn-tail handling, demo isolation, watch continuity,
data deletion and opening a definition with no local data.

### [x] 2. Round-trip typed values independently of presentation

Implemented in `saved_notebook_value.rs`, `saved_pipeline_shape.rs`,
`saved_mapped_entry.rs`, `saved_notebook_binding.rs` and `shell_projection.rs`.
Offline round trips passed for filtered rows, mapped metadata, projected
Entra IDs, optional principal names and booleans, including exclusion of
discarded data. The registry supplies explicit scalar and dynamic decoders,
plus optional values and vectors of optional values for shared registrations.
Saving checks for a unique shape identifier and a shared constructor without
decoding the payload a second time. The timeline adapter retains its typed
record list. The headless egui test restored normal and demo group selections.

The projection test drops the original workspace before running `where`,
`sort`, `reverse`, `limit` and repeated `select` on a restored variable.
The timeline test pipes two restored records through `limit 1` and checks the
remaining record's type. A missing decoder produces an entry-specific error
while an unrelated value still loads. Missing directory accounts and demo
scope restrictions produce a dismissible explanation.

Store each payload and its typed fields as native JSON. Decode payloads
independently so an unavailable type does not prevent opening other entries.

Define a versioned Facet JSON document with notebook ID, a `cells` map keyed by
cell ID and a `variables` map keyed by name. Include source digest, execution
identity and binding ownership as applicable. Share payloads by reference when
a result and a variable are the same value. Prune unreachable payloads.
Keep `ValueProvenance` and `max_share_tokens` on each logical reference, even
when bytes are shared. Reapply both before exposing any restored output or
binding. Follow `NotebookCellOutputSnapshot` for metadata, retaining restrictions
on hidden inputs. Missing or invalid disclosure metadata must fail closed.

Prove a stable type identifier and registered decoder can rebuild a usable
`CliOutput` before wiring up the UI. Inspect `shell_projection.rs`,
`shell_pipeline_shape.rs` and `shell_mapped_entry.rs`. Persist only visible
projected fields and the metadata needed to reconstruct their types. Exclude
hidden source rows, execution contexts, credentials held by the runtime and
live stream handles. Report unsupported values individually. Never silently
restore a typed binding as generic JSON.

#### Required round trips before UI work

1. Resolve `RegisteredShape::qualified_name()` through `RegisteredShapeIndex`
   within a format version. Check decoder availability separately. Use
   `ShellDecodedValue` for registered owned values and explicitly cover
   `ShellEntraGroupSelection<ShellEntraGroupSummary>` alongside the normal
   selection. Test scalars, dynamic `Value`, options, results, vectors and
   Arc wrappers. Supply missing registrations or typed codecs for supported
   combinations. For the one custom production row selector in
   `azure_devops_build_timeline_cli.rs`, restore the typed timeline with
   `CliOutput::facet_with_pipeline_rows(timeline, |timeline| &timeline.records)`.
   Keep this adapter local to the timeline type and avoid a generic selector
   framework. Reject unknown or ambiguous types per entry.
2. Materialize `ShellRowSelection` in visible order using `selection.peek(i)`.
   Encode a typed list with its element type even at zero rows. Never serialize
   its unfiltered source or rely on the dynamic `peek_facet()` list.
3. For a single selected column, encode only visible typed values as `T` or
   `Vec<T>`. For ad hoc records, give `ShellProjection` a detached backing
   containing only decoded typed fields or columns and their ordered schema.
   Rebuild its visible view from those values. The restored object must work
   without the original `source: CliOutput`, including `row`, `field`,
   `view_field`, `reorder` and `ShellPipelineShape::from_output`.
4. Add a dedicated mapped-entry codec for individual rows and lists. Facet
   skips `key_shape`, `value_shape` and `key_account`. Encode the key type
   by qualified name and describe value shapes recursively using type IDs,
   including reflected pipeline rows, serialized values, lists and ordered
   projection fields with their list flag. Reject unsupported foreign shapes
   explicitly. Preserve only a non-secret account selector for directory links.
   If unavailable locally, disable the link until the user chooses an account.
   Never restore credentials or silently substitute a default account.
5. Custom Text closures cannot be serialized. Use Facet Pretty as the restored
   Text fallback while preserving Rich, Tree, JSON, Facet Pretty and Result shape.

Run `cargo test -p cloud_terrastodon_shell --lib notebook_persistence`.
Verify fresh-session selection, mapped entries, empty typed lists, optional
fields and projected Entra IDs through downstream commands and shape inspection.
Combine `where`, `sort`, `limit` and repeated `select` with typed field access
after restart. Check excluded row and field sentinels are absent from file bytes
and inaccessible in memory. Test empty projected lists nested in mapped values,
both Entra selection types, missing accounts and unknown decoder diagnostics.
Verify `| hide` and hidden variable inputs remain hidden from agents even for
shared cells, and that token limits survive deduplication. Verify a restored
timeline retains its full object view and pipes its records through `limit`.

### [ ] 3. Integrate policy, writes and restore

Implemented in the shell journal, `notebook_local_data.rs`,
`notebook_data_change.rs`, shell variables, cell execution and the egui
workspace and registry. A temporary-store test covers a typed result, a
hidden binding, a share limit, clearing and keeping the explicit preference.
Tests also passed for CLI hydration, nested isolation, private event filtering,
stale writes after clearing, rename, fork and preserving an unreadable file.

Additional tests cover reverse execution order, replacement by an unsaved cell,
producer edits and deletion, separate notebooks using the same name, and
generated versus explicitly named temporary variables. Concurrent writers
can update distinct names. A stale clear, rename or save leaves the file
unchanged. A Windows sharing violation during publication restores the
original journal and data. The test releases the handle and retries the edit.
These checks cover reported failures while the process is running. They do
not simulate termination between writes to the two files.

Extend notebook events and snapshot replay with default-off preferences.
Use `shell_variables.rs` and `notebook_session_outputs.rs` to capture committed
values. Integrate with `crates/ui_egui/src/notebook_workspace.rs` and
`notebook_registry.rs` before previews initialize. Keep persistence independent
of disclosure, trust and automatic evaluation. A restored result is a snapshot,
never evidence of a new execution.

- Include cell and variable preferences in `RevisionRestored` and forks.
  Old events default to no saving. Restore the target revision's preferences
  without replaying historical values. Invalidate incompatible local entries.
  Filter preference events and nested restored state in `retain_shared_events`
  so agent watches never reveal private cell IDs or variable names. Apply
  current disclosure and provenance checks to every read, including CLI fallback.
  Extend `NotebookShowArgs::redact_for_origin`, shared by notebook show and
  cell list, to strip private cells' `save_results` flags and omit
  `saved_variables` names from agent snapshots. Keep the private-cell guard
  on cell show. Redact before serialization in every output format.
- In `NotebookRegistry::refresh_open`, load and decode local data alongside
  the definition in the background. Keep `accept` and `from_snapshot` free
  of disk I/O. Hydrate once per open without overwriting newer live edits.
  Suppress initial automatic evaluation. Later user-triggered auto-evaluations
  follow the same save policy without inventing execution revisions.
- Stage binding changes until a successful run in both egui and
  `NotebookCellRunArgs`. Track the actual committed writes. After the run
  outcome commits, standalone CLI runs use the same save and invalidation
  hook as egui, including removal of stale successes after failures.
  Nested and agent runs append execution metadata only. They never clear or
  replace saved values. History displays bounded, non-hidden text previews
  from this session by committed revision. The roaming journal omits them.
- Load saved bindings for `ct notebook cell run` only into the fresh, empty
  workspace owned by standalone `NotebookArgs::invoke`. Never infer standalone
  mode from an empty caller workspace. Nested calls must neither overwrite live
  bindings nor inject local snapshots into an outer session. Never expose
  hidden-provenance or private-cell saved bindings to `ExecutionOrigin::Agent`.
  `ct notebook cell output show` prefers matching live output,
  then a matching saved snapshot. Never substitute a different revision
  or run a command to satisfy a read. Keep agent access subject to the
  same restrictions as live sessions.

Serialize changes off the UI thread. Coordinate writers, reject stale updates,
atomically replace the data file and flush pending changes on close. Check the
current policy, notebook identity and source before restore. Ignore incompatible
entries with a visible warning. Preserve an unreadable file for recovery and
report failed writes. Avoid restoring deleted data after undo or revision restore.
Each ordered writer remembers the generation observed before enqueueing and
its own subsequent commits. Under the journal lock, check the last generation
for each affected cell, binding and clear. Include bindings invalidated by
their producer. Merge unrelated writes and reject conflicts before advancing
either file. After a clear, a digest lets the writer detect a delayed save
without retaining the variable name in the local data file. Timestamps
describe capture time and do not order writes.

Prepare and sync the local replacement before appending a dependent event.
If publication fails, roll back the append under the same lock. A completed
execution with an unsupported result still records its outcome and invalidates
the old result. Reflect the actual revision, save flags, sizes and errors back
to the workspace. On workspace close and `MyApp::on_exit`, drain pending writes
in order with a bounded wait and surface timeouts or failures.

Run `cargo test -p cloud_terrastodon_shell --lib notebook_persistence`.
Exercise every row in the table, reverse execution order, delayed writes,
failed runs, interrupted saves, corrupt data, stale revisions and two notebooks
with the same variable name. Confirm no payload leaks into the roaming log.
Cover generated and user-named `temp1`, agent event redaction, fork and undo,
CLI partial failure and fresh-process reads, reopening without auto-evaluation,
two writers racing a clear, and immediate shutdown after changing preferences.
Verify unset and UI removal preserve the preference across restart and a new
assignment saves again. Test agent show, cell list and cell show alongside
event watch. Compare standalone CLI writeback and failure invalidation with
egui, and verify isolation for both empty and populated outer workspaces.

### [ ] 4. Expose controls and verify restart behavior

Controls live in the cell toolbar, selection menu and Variables pane.
`notebook_persistence_cli.rs` implements standalone management. See
[CLI and egui parity](../cli-egui-parity.md#save-notebook-results-and-variables)
for examples.

**Offline verification**

The focused offline run passed 55 tests across six crates. The shell suite
passed 33, egui 10, the shared inspector 4, the registry 5, the entry point 2
and pathing 1. `./check-all.ps1` passed with existing unused dependency
warnings in the Azure types, HCL types and zombies manifests.

The headless restart test queues a cell selection and an independent
variable, calls the exit handler's write drain before another frame, drops
the registry and reopens in a fresh egui context. Other tests cover immediate
and consecutive renames, promoting a temporary binding, local sizes and clear
state, rejected saves, session-only previews, unset and reassignment, and
agent rejection of local policy commands. All use isolated stores and
generated values. Run the checks from the checkout in a temporary PowerShell
session.

```pwsh
$env:CLOUD_TERRASTODON_PROFILE = Join-Path (Get-Location) 'target/isolated-notebook-tests'
$env:CARGO_NET_OFFLINE = 'true'
$env:TEMP = Join-Path (Get-Location) 'target/notebook-test-temp'
$env:TMP = $env:TEMP
New-Item -ItemType Directory -Force -Path $env:TEMP | Out-Null

cargo test --offline `
    -p cloud_terrastodon_shell -p cloud_terrastodon_ui_egui `
    -p cloud_terrastodon_ui_shell -p cloud_terrastodon_pathing `
    -p cloud_terrastodon_registry -p cloud_terrastodon_entrypoint `
    --lib --config profile.test.debug=0 -- `
    notebook_store::tests `
    notebook_persistence `
    nested_notebook_tests_use_the_saved_selection `
    select_command::tests `
    shell_row_selection::tests `
    notebook_cell_run_and_event_watch_protect_private_and_hidden_values `
    notebook_frames_reuse_snapshot `
    notebook_variable_table_opens_the_value `
    notebook_selection_moves_cuts `
    mapped_group_inspector_retains_group_and_variant_payload_types `
    reflected_object_inspector::tests `
    selected_fields_stay_typed_in_saved_and_reordered_projections `
    notebook_result_shape_keeps_projected_fields_across_presentations `
    registered_shape_index::tests `
    notebook_shell_commands_curate_address_revisions_and_enforce_private_disclosure `
    catalog_exposes_nested_targets_without_requiring_each_child_to_register `
    all_contract_registrations_resolve_a_registered_thing `
    arbitrary_value_registrations_include_all_automatic_collection_forms
./check-all.ps1
```

**Remaining checks** — Use an isolated desktop profile for a full process
exit during pending writes, simultaneous CLI and window edits, and an
interactive cleanup. The path allowlist test checks separation without
running a cleanup command. No production journals or live accounts are needed.

Update `notebook_cell/notebook_cell_controls.rs`, `notebook_cell_selection.rs`
and `notebook_variable_details.rs` under `crates/ui_egui/src`. Support mixed
selections, save status, per-item clearing and clearing all local notebook data.
Expose equivalent policy, inspection and clearing operations through the existing
notebook CLI using shared shell logic. Restrict preference changes, local data
inspection and clearing to standalone `ExecutionOrigin::User` calls. Follow
`NotebookCommand::Profile` during shell preparation and enforce origin at
dispatch before local data access. Keep ordinary output reads subject to
disclosure checks. Document locations, privacy and reset behavior.

Add **Select all** to the Cells menu and scope Ctrl+A to gutter focus so text
editing keeps its shortcut. Show **Save execution results** in both the
selection toolbar and the cell menu. Show the affected count when the clicked
cell belongs to the selection. Otherwise target only that cell. Display mixed
state explicitly. Keep saved names with no local value visible and removable
even when the Variables pane has no live rows. Label restored outputs
**Saved snapshot** with capture time. Show local size and per-entry errors.

Run `cargo test -p cloud_terrastodon_ui_egui --lib notebook_persistence`
and `./check-all.ps1`. In an isolated offline workspace, save two selected
cells and one independent variable, close the app and reopen. Verify Rich,
Facet Pretty, Result shape and a downstream `var show` pipeline. Confirm
agent attempts to inspect, change or clear local persistence are rejected
without exposing names or modifying files. Confirm unsaved values stay
absent, no prompt runs, cache clearing leaves saved data
intact and a second empty local root opens cleanly. Finish when these checks
and the earlier steps pass. Cloud sync, cross-device value transfer and saving
every historical execution are outside this plan.
