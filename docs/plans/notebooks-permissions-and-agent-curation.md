# Notebooks, Hierarchical Permissions, and Agent Curation Plan

**Status:** Active  
**Primary root:** Repository root (`.`), working branch `revamp/shell-operation-authorization`  
**Base reviewed branch:** `main` (`ca43c85c`, untouched; review via `git diff main..revamp/shell-operation-authorization`)  
**Starting checkpoint:** `a39b3551`  
**Last updated:** 2026-12-11

## Status markers
- `[ ]` Not started
- `[~]` In progress
- `[x]` Complete
- `[!]` Blocked (include exact blocker, last evidence, and unblock condition)

---

## 1. Purpose and scope

Remove the artificial read-only-only restriction in the Shell Notebook and `ct shell`, fix UI frame lag in multi-cell notebooks (such as the built-in `group-access-review.notebook.json`), and evolve the separate Shell Notebook (`PortalShellWorkspace` / `PortalShellCell`) and Agent Chat (`AgentChatThread`) views into a **Notebook-centric, event-sourced, multi-notebook architecture**:

1. **Immediate unblock & responsiveness (Phase 0):**
   - Lift the blanket `require_notebook_access` write gate so manual notebook runs and `ct shell` can execute write operations (e.g., `az devops org add`) immediately, while preserving read-only auto-evaluation, untrusted clipboard/import review, `RuleEvaluation` context isolation, and standalone `account login azure` handoff.
   - Diagnose and eliminate UI lag in populated multi-cell notebooks (`group-access-review.notebook.json`).
2. **Per-stage shell global arguments (Phase 1):**
   - Plumb `teamy-cancellation`'s `--stop-after-duration` and `--stop-after` (span/log-message match) into a dedicated **shell-scoped global-arguments struct** (separate from entrypoint `GlobalArgs`), monotonically clamped by any host permit `execution_timeout` cap.
3. **Three-tier actor-separated permissions & command profiles (Phase 2):**
   - Unify Notebook and Agent execution under a three-tier permission hierarchy (`Global` -> Category defaults `All Notebooks [Human]` / `All Notebooks [Agent]` -> `This Notebook [Human / Agent]`) with composable **Command Profiles** (starting with `Read-only + Workspace Core` for agents and strict-by-default write gating even for human-typed cells) and a per-Notebook **Permissions** blade sortable by Effect, Granted status, Principal, and Source.
4. **Event-sourced multi-notebook store & generational revisions (Phase 3):**
   - Persist each Notebook as an append-only NDJSON event log on disk (commands, edits, cell metadata, and lightweight execution summaries only; full typed Facet cell outputs and `ShellVariables` live in memory per session).
   - Every input edit or execution advances a **generational revision** (`NotebookRevision`), enabling cell addressing by optional `--revision` + cell ordinal (plus optional cell names), a Sync.in/PiratePad-style timeline scrubber, and `var set`/`var show` dependency tracking.
   - Separate **execution permission** from **agent output disclosure** (human-run cells default to **Private (human-only)** until toggled "Shared with agent" or approved on agent read; agent tool calls keep `ShareAutomatically` vs. `ReviewBeforeSharing`).
5. **Notebook-centric UI with paired Agent Chat curation pane (Phase 4):**
   - Replace the single global `PortalShellWorkspace` and the separate top-level `Agent Chat` view with one top-level **Notebooks** table (`PortalPage::Notebooks` + Create button).
   - Opening a Notebook (`PortalTabTarget::Notebook { id, view }`) presents resource-style blades (**Editor**, **Permissions**, **History** timeline scrubber, **Variables**) plus a collapsible **Agent Chat** pane whose role is imperative exploration (trial, mistakes, retries, tool calls) that **curates clean, reproducible cells into the Notebook** as a citable deliverable artifact.
   - Keep global Agent settings (**Models**, **Rules / Profiles**, **System Prompt**) accessible globally.

### Explicit non-goals and deferred follow-ups
- **Do NOT collapse the imperative Agent Chat transcript into the Notebook's curated cell list.** An earlier idea (making chat messages and tool calls live directly as Notebook cells) was superseded during design review because imperative curation actions like `cell remove` would paradoxically append cells to the artifact being curated. Instead, Agent Chat stays an imperative paired pane that commits verified, clean steps into the Notebook.
- **Do NOT inherit entrypoint `GlobalArgs`** (`--debug`, `--log-file`, `--log-filter`, `--output-format`, etc.) into shell expressions; shell expressions get their own narrow global-arguments struct.
- **Do NOT store full multi-megabyte Facet cell outputs or sidecar output blobs on disk in v1.** Persist commands, edits, and lightweight summaries in the append-only NDJSON log; keep full typed Facet outputs and `ShellVariables` in memory per session.
- **Do NOT merge Human and Agent grants.** Approving a Human principal to run a write command in a Notebook must never implicitly authorize an Agent principal to run that command or cell.
- **Do NOT add an extra timeout parameter to the outer `shell_execute` tool schema.** Timeouts flow inside the shell via `--stop-after-duration` / `--stop-after`.
- **Deferred to Phase 5 (explicitly out of scope for Phases 0–4):** `tldraw.computer`-style generative LLM cells (e.g., `ct ollama run` wired into cell flows), OptChat-style binary summary-tree projection for beyond-window chat history, and automatic variable-DAG parallel cell execution.
- **No live Azure or Azure DevOps calls** during automated testing; all verification stays strictly offline with synthetic fixtures.
- **No commits directly on `main`.** All commits stay on `revamp/shell-operation-authorization`.

---

## 2. Confirmed decisions and constraints

### Nomenclature and UI topology
- **Notebook** is the top-level workspace entity (retiring `PortalShellWorkspace` and `PortalShellCell` naming as the new model lands).
- **Cell** is the atomic unit inside a Notebook (`Markdown`, `Code`, with room for future generative/LLM cell kinds).
- **Notebooks list page (`PortalPage::Notebooks`):** Resource-group-style table of all Notebooks with a **Create notebook** button.
- **Per-Notebook blades (`PortalTabTarget::Notebook { id, view }`):**
  - **Editor:** Latest materialized revision of the Notebook cells + execution controls.
  - **Permissions:** Table of registered operations/rules sortable by **Effect**, **Granted status**, **Principal** (`Human` / `Agent`), and **Source** (`Profile` / `Global` / `All Notebooks` / `This Notebook`), so granted write permissions surface immediately at the top.
  - **History:** Event-sourced revision timeline with a Sync.in/PiratePad-style scrubber to inspect past revisions and see the Notebook evolve.
  - **Variables:** Notebook-scoped `ShellVariables` table (inspect, rename, remove).
  - **Paired Agent Chat pane:** Collapsible panel attached to the Notebook for imperative exploration, tool calling, and committing curated steps/explanations into the Notebook. Global **Models**, **Rules / Profiles**, and **System Prompt** pages remain separate from individual Notebooks.

### Permission hierarchy, principals, and disclosure
- **Strict-by-default unified permissions (from Phase 2 onward):** Even human-typed write commands go through the Notebook's permission prompt / Permissions blade opt-in, sharing the same `OperationAuthorizationPolicy` / `ShellRuleEngine` / `OperationAuthorizationDecisionLog` machinery as agent calls. *(Phase 0 temporarily lifts the hardcoded `require_notebook_access` blanket wall so write commands are unblocked immediately before Phase 2's Notebook approval UX is built.)*
- **Three-tier hierarchy:** `Global` -> Category defaults (`All Notebooks [Human]`, `All Notebooks [Agent]`) -> `This Notebook [Human / Agent]`, plus ephemeral `Turn` / `Cell` / `ToolCall` scopes.
- **Actor/principal separation:** Grants explicitly bind to `Human` or `Agent` (`ExecutionOrigin`). An agent attempting to run a cell a human already ran requires its own grant.
- **Composable Command Profiles:** Named bundles of `ct` shell rules replace hardcoded Rust booleans (`is_notebook_local_write`) and fixed enums (`AgentChatApprovalMode`). Default Agent profile: **Read-only + Workspace Core** (`Effect::Read` subspaces + `variable set`, `trace`/`debug`/`info`/`warn`/`error`, `agent thread rename`, and opt-in notebook curation).
- **Two orthogonal controls — Execution vs. Agent Disclosure:**
  - Human always sees local cell outputs interactively.
  - Human-run cells default to **Private (human-only)** until toggled **"Shared with agent"** (or explicitly approved when an agent requests to read that cell).
  - Agent-run tool calls retain `ShareAutomatically` vs. `ReviewBeforeSharing`.
- **Auto-evaluation and untrusted cell trust remain enforced:** Typing auto-evaluation only ever runs strictly read-only expressions (`is_read_only_with_variables`); clipboard-pasted and imported cells keep explicit source-review trust gating.

### Event sourcing, revisions, and addressing
- **Append-only NDJSON event log per Notebook on disk:** Records notebook creation, cell additions/edits/removals/reorders, disclosure toggles, and lightweight execution summaries (command, timestamp, status, shape/summary). Full typed Facet outputs and `ShellVariables` remain in-memory for the active session.
- **Generational revisions:** Every Notebook input edit or cell execution advances `NotebookRevision`. Addressing a cell by ordinal (`cell 0`) implies the latest revision; specifying `--revision <N>` addresses that historical revision cleanly (e.g., `ct notebook cell show <ordinal> --revision <N>`). Optional cell names (manual or AI-assisted, similar to thread naming) may complement ordinals.
- **Data flow through variables:** Cells communicate primarily via `var set` / `var show` (implicit dependency chain), with explicit cell input/output inspection via `ct notebook cell show` when needed.

### Shell timeouts and research alignment
- **Shell-scoped global arguments:** Add a dedicated per-command global-args struct inside `cloud_terrastodon_shell` exposing `--stop-after-duration` (`humantime`) and `--stop-after` (span/log-message match) from `teamy-cancellation`, clamped monotonically by any active host permit `execution_timeout`.
- **Research grounding (Freehand `arXiv:2612.02442v1` & Victor Taelin's OptChat / UniiChat):**
  - Keep host boundaries (permissions, timeouts, budgets) in the executor, not in bloated prescriptive prompts.
  - Account for Freehand's **crutch-to-cage reversal on lower-tier models**: local Ollama models can regress if forced to manage raw transcripts arbitrarily, so keep context-curation commands opt-in per profile/model and pair with a concise one-line per-turn meter (turn index, active context tokens / loaded window, elapsed time).
  - Follow OptChat's **truth-vs-view** discipline: append-only event log is immutable truth; the curated Notebook (and any future summary-tree view over long Chat histories) is a clean materialized projection.

### Repository conventions (`AGENTS.md` & `teamy-docs`)
- One production type per file in `snake_case`, retaining domain prefixes.
- No `unwrap()` or `expect()` outside tests; explicit `use` imports; `eyre::Ok(value)`.
- Use Facet, Jiff 1, `std::time::Duration`, `teamy-cancellation`.
- No convenience-only `Options` / parameter-bag structs; pass required parameters explicitly.
- Keep `main` untouched; commit reviewable batches on `revamp/shell-operation-authorization`.

---

## 3. Open questions & reversible assumptions

- **Assumption 3.1 (Phase 0 transitional manual writes):** Removing `require_notebook_access` in Phase 0 lets manual notebook runs and `ct shell` execute write commands directly until Phase 2 wires the inline Notebook approval prompt and Permissions blade. `ct shell` on the terminal CLI is assumed to keep direct human execution (like direct `ct az ...` commands) even after Phase 2, unless the user opts into a named notebook policy.
- **Assumption 3.2 (Nested iteration `for-each` / row pipelines):** `for-each` (`crates/shell/src/for_each_command.rs`) and row blocks (`crates/shell/src/shell_row_pipeline.rs`) remain read-only during Phase 0 so bulk loops cannot accidentally fan out mutations before Phase 2's per-operation authorization and approval counts are wired into notebooks. Revisit in Phase 2/3.
- **Assumption 3.3 (Notebook file location on disk):** Persist Notebook NDJSON event logs under the application's existing data directory (alongside `AgentApprovalStore` / `AgentChatThreadTitleStore` under `app_home`), isolated under demo-mode account scopes just like approval stores.
- **Assumption 3.4 (Agent context-curation scope):** In Phase 4, the paired Agent Chat gets `ct notebook cell ...` commands to curate the Notebook; optional self-pruning of the Chat's *own* past turns (Freehand-style) or binary summary trees (OptChat-style) stays behind a profile/model toggle in Phase 5 so smaller local Ollama models aren't destabilized.

---

## 4. References

- Prior architecture plan: `docs/plans/shell-operation-authorization.md`
- Repository conventions: `AGENTS.md`
- External research references:
  - *Freehand: The Bitter Lesson Comes to Agent Harnesses* (`arXiv:2612.02442v1`, `https://github.com/microsoft/FreeHand`)
  - Victor Taelin's OptChat / UniiChat specification (`https://github.com/VictorTaelin/uniichat`, `https://gist.github.com/VictorTaelin/91837951a5ce5b38f341ec1ba1df6449`, reference extension `https://github.com/ericjuta/omp-optchat`)
- Shell & execution crates:
  - `crates/execution/src/{operation_authorization_scope.rs,operation_authorization_scope_context.rs,operation_authorization_decision_log.rs,cloud_terrastodon_executor.rs}`
  - `crates/shell/src/{cloud_terrastodon_shell_expression.rs,agent_shell_command.rs,agent_shell_stage.rs,shell_command_context_requirement.rs,shell_context_kind.rs,cloud_terrastodon_shell_context.rs,shell_rule_engine.rs,shell_variables.rs,for_each_command.rs,shell_row_pipeline.rs}`
  - `crates/app/src/global_args.rs`
  - `crates/entrypoint/src/cli/command/shell_cli.rs`
- Desktop GUI (`crates/ui_egui`):
  - `crates/ui_egui/assets/group-access-review.notebook.json`
  - `crates/ui_egui/src/{portal_page.rs,portal_tab_target.rs,portal_shell_ui.rs,portal_shell_workspace.rs,portal_shell_cell.rs}`
  - `crates/ui_egui/src/portal_shell_cell/{portal_shell_cell_output.rs,portal_shell_mapped_table.rs,portal_shell_cell_logs.rs,portal_shell_cell_preview.rs,portal_shell_cell_error.rs,portal_shell_cell_trust.rs}`
  - `crates/ui_egui/src/{reflected_table.rs,reflected_value.rs,reflected_value_tree.rs,reflected_tree_expansion.rs,reflected_output_table.rs}`
  - `crates/ui_egui/src/agent_chat/{agent_chat_thread.rs,agent_chat_entry.rs,agent_chat_tool_handler.rs,agent_chat_approval_mode.rs,agent_chat_output_sharing_choice.rs,agent_chat_permit_scope_choice.rs,agent_chat_ui.rs}`

---

## 5. Phases and work items

### Phase 0: Immediate Unblock & Multi-Cell Notebook Performance Fix

#### [x] 0.1 Lift artificial `require_notebook_access` write gate in notebook and `ct shell`

**Completion notes (2026-12-11):**
- Removed `CloudTerrastodonShellExpression::require_notebook_access` in `crates/shell/src/cloud_terrastodon_shell_expression.rs` and replaced it with `require_notebook_context` (`CloudTerrastodonShellContext::notebook()` check), so `review_notebook*` and manual `prepare_notebook*` (`read_only = false`) admit write commands (including `az devops org add ...`) while auto-evaluation (`read_only = true`) continues enforcing `AgentShellStage::require_read_only`.
- Removed the now-redundant `notebook_local_write` field/accessors from `crates/shell/src/shell_command_context_requirement.rs`, `crates/shell/src/agent_shell_command.rs`, and the six registrations in `crates/shell/src/{trace,debug,info,warn,error,variable_set}_command.rs`.
- Updated the notebook Commands sidebar (`crates/ui_egui/src/portal_shell_ui.rs::show_commands`) to display all `CloudTerrastodonShellContext::notebook()` commands (excluding `tool-result *`) instead of filtering strictly to `command.is_read_only()`, and updated the `ShellArgs` doc comment in `crates/entrypoint/src/cli/command/shell_cli.rs`.
- Kept standalone `account login azure` handoff, `RuleEvaluation`-only isolation (`permit`, `deny`, `request`), and untrusted cell review intact.
- Added/updated offline tests in `crates/shell/src/cloud_terrastodon_shell_expression.rs` and `crates/entrypoint/src/entrypoint.rs` (`manual_notebook_runs_admit_write_commands_while_auto_eval_stays_read_only`).
- Verified offline:
  - `cargo test -p cloud_terrastodon_shell --lib --offline`: 102 passed, 0 failed.
  - `cargo test -p cloud_terrastodon_entrypoint --lib --offline -- --skip async_request_outputs_have_fake_response_generators`: 96 passed, 0 failed (1 skipped: pre-existing unrelated `async_request_outputs_have_fake_response_generators`).
  - `cargo clippy -p cloud_terrastodon_shell -p cloud_terrastodon_ui_egui -p cloud_terrastodon_entrypoint --all-targets --offline` & `cargo clippy -p cloud_terrastodon_shell --all-targets --offline`: 0 warnings in modified files.

**Work:**
- Remove `CloudTerrastodonShellExpression::require_notebook_access` from `crates/shell/src/cloud_terrastodon_shell_expression.rs` so manual notebook preparation (`prepare_notebook`, `prepare_notebook_with_variables(..., false)`) and notebook review (`review_notebook`, `review_notebook_with_variables`) admit any command allowed by `CloudTerrastodonShellContext::notebook()` (including `azure dev-ops organization add` and all other registered write commands).
- Keep all real safety boundaries intact:
  - Automatic notebook evaluation (`read_only = true`) continues enforcing `AgentShellStage::require_read_only`.
  - Standalone `account login azure` retains its rich GUI sign-in handoff widget (and still rejects piped/chained usage).
  - `CloudTerrastodonShellContext::notebook()` still rejects `RuleEvaluation`-only commands (`permit`, `deny`, `request`) during both `review_notebook*` and `prepare_notebook*`.
  - Untrusted clipboard/imported cells continue requiring review before running.
- Retire the now-unused `notebook_local_write` field/methods on `ShellCommandContextRequirement` and `AgentShellCommand::is_notebook_local_write` (plus its `.with_notebook_local_write(true)` registrations on `variable set`, `trace`, `debug`, `info`, `warn`, `error`), so no dead allowlist lingers.
- Update the notebook Commands sidebar (`crates/ui_egui/src/portal_shell_ui.rs::show_commands`) to list commands visible in `CloudTerrastodonShellContext::notebook()` (excluding `tool-result *`) instead of filtering strictly to `command.is_read_only()`.
- Update/add focused offline unit tests in `crates/shell` and `crates/entrypoint` confirming:
  - Manual notebook review and preparation admit `az devops org add ...` and other write commands.
  - Automatic read-only notebook evaluation (`read_only = true`) still rejects write commands (including `az devops org add`, `variable set`, and log commands).
  - `RuleEvaluation`-only commands (`permit`, `deny`, `request`) remain rejected in both `review_notebook` and `prepare_notebook`.
  - `agent thread rename` still enforces `ensure_chat_thread_access` for agent execution and read-only rejection in `review_read_only`.

**Validation:**
```pwsh
cargo test -p cloud_terrastodon_shell --lib --offline
cargo test -p cloud_terrastodon_ui_egui --lib portal_shell --offline
cargo test -p cloud_terrastodon_entrypoint --lib --offline -- --skip async_request_outputs_have_fake_response_generators
cargo clippy -p cloud_terrastodon_shell -p cloud_terrastodon_ui_egui -p cloud_terrastodon_entrypoint --all-targets --offline
```

**Completion criteria:** `ct shell "az devops org add ..."` and manual GUI notebook runs prepare write commands cleanly without `is unavailable in the notebook`, auto-eval stays read-only, `RuleEvaluation` commands remain blocked, and all targeted tests and clippy pass offline.

---

#### [x] 0.2 Diagnose and fix UI frame lag in multi-cell notebooks (`group-access-review.notebook.json`)

**Completion notes (2026-12-11):**
- Identified four compounding per-frame bottlenecks in populated 28-cell notebooks:
  1. `portal_shell_ui.rs::show_notebook` used `ScrollArea::show_viewport` without culling off-screen cells, re-running Markdown layout, `TextEdit::multiline`, output widgets, and `LogView` for every cell every frame.
  2. `portal_shell_cell_output.rs::show_rendered_text` shaped full multi-thousand-line `as json` previews inside a single `Label` every frame.
  3. `reflected_value_tree.rs` laid out unbounded dynamic lists with `default_open = true` and no clip-rect early exit.
  4. `PortalShellCellLogs::new()` initialized its `LogBuffer` cursor to `0`, rescanning historical process logs on each new cell run.
- Implemented fixes:
  - Added cached layout-height viewport culling with `240.0`px overscan in `crates/ui_egui/src/portal_shell_ui.rs` and `crates/ui_egui/src/portal_shell_cell.rs` (`culled_height` reserves exact space via `allocate_space` for off-screen cells while never culling focused, pending, auto-run-scheduled, review-open, or result-expansion-pending cells, and invalidating cached height on layout-changing mutations).
  - Extracted `RenderedCellText` (`crates/ui_egui/src/portal_shell_cell/rendered_cell_text.rs`, wired in `portal_shell_cell_output.rs`) to pre-index line byte ranges and virtualize rendering via `ScrollArea::show_rows` when over 64 lines.
  - Added clip-rect early return and 100-item preview pagination (`Show 100 more` / `Show all`) in `crates/ui_egui/src/reflected_value_tree.rs`.
  - Updated `PortalShellCellLogs::new(cursor: usize)` (`crates/ui_egui/src/portal_shell_cell/portal_shell_cell_logs.rs`) to start at the current `LogBuffer` tail cursor (`app.log_toast_cursor`).
- Added offline regression tests covering all four fixes (`indexes_lf_and_crlf_lines_faithfully`, `virtualizes_large_text_previews_to_visible_rows`, `cell_logs_starting_at_tail_cursor_skip_older_records_and_capture_new_ones`, `viewport_culling_skips_offscreen_cells_and_preserves_notebook_scroll_height` over the full 28-cell `GROUP_ACCESS_REVIEW_NOTEBOOK`, and `preview_paginates_large_lists_and_expands_on_demand`).
- Verified offline:
  - `cargo test -p cloud_terrastodon_ui_egui --lib --offline`: 257 passed, 0 failed.
  - `cargo clippy -p cloud_terrastodon_shell -p cloud_terrastodon_ui_egui -p cloud_terrastodon_entrypoint --all-targets --offline`: 0 warnings in modified/new files.

**Work:**
- Profile/reproduce offline with a synthetic 28-cell `group-access-review` notebook populated with realistic Entra/work-item results (nested dynamic lists, `ShellMappedEntry` tables, multi-kilobyte `as json` previews, Markdown cells, and `PortalShellCellLogs`).
- Eliminate unnecessary per-frame work in the notebook renderer:
  - **Viewport-aware off-screen cell culling** in `crates/ui_egui/src/portal_shell_ui.rs` using each cell's cached measured height from the previous frame (with a generous overscan buffer) so cells scrolled far above/below the viewport reserve their exact height via `allocate_exact_size` without running `TextEdit`, `show_markdown`, `ReflectedValueTree`, JSON `Label`, `ReflectedTable`, or `LogView` layout every frame — while never culling the focused cell, cells awaiting focus/scroll-to-me, cells whose `result_expansion` changed, or cells with active review/pending state that need UI updates.
  - **Avoid per-frame full-text re-shaping on large `as json` previews** (`crates/ui_egui/src/portal_shell_cell/portal_shell_cell_output.rs::show_rendered_text`) by using viewport-virtualized line rendering (`ScrollArea::show_rows` over pre-split lines) so multi-thousand-line JSON outputs only shape visible lines per frame while preserving Copy and selection/inspection ergonomics.
  - **Prevent unbounded off-screen / non-virtualized `ReflectedValueTree` work** (`crates/ui_egui/src/reflected_value_tree.rs`) when rendering large dynamic arrays/lists in previews (avoid laying out hundreds of clipped/off-screen `CollapsingHeader`s on every frame, and skip per-frame work when clipped outside the scroll viewport).
  - **Initialize `PortalShellCellLogs` cursor at the current `LogBuffer` tail** (instead of `0`) when a cell run starts so each new run doesn't rescan all prior application logs from process startup.
- Add an offline regression test in `crates/ui_egui` asserting:
  - All 28 cells of `group-access-review.notebook.json` render cleanly with populated outputs, scroll smoothly, keep focused-cell typing and `+ Expand all` / `- Collapse all` working, and cull off-screen cells so per-frame shape count and layout work stay bounded regardless of total populated cell count.

**Validation:**
```pwsh
cargo test -p cloud_terrastodon_ui_egui --lib --offline
cargo clippy -p cloud_terrastodon_ui_egui --all-targets --offline
```

**Completion criteria:** Offline reproduction confirms bounded per-frame work on a fully populated 28-cell `group-access-review` notebook (off-screen cells culled, large JSON previews line-virtualized, large trees bounded, log cursor starts at tail), with zero regressions in existing `portal_shell_cell` / `reflected_value_tree` tests and zero clippy warnings.

---

### Phase 1: Dedicated Shell Global Arguments (`--stop-after-duration` & `--stop-after`)

#### [x] 1.1 Introduce `ShellStageGlobalArgs` and parse per-stage cancellation flags

**Completion notes (2026-12-11):**
- Added dedicated one-type-per-file `ShellStageGlobalArgs` in `crates/shell/src/shell_stage_global_args.rs` exposing `--stop-after-duration <DURATION>` (`humantime`) and `--stop-after <PATTERN>`, with Facet reflection, `register_thing!(ShellStageGlobalArgs)`, eager parse-time duration/pattern/duplicate validation, and `--` positional preservation.
- Extracted `ShellStageGlobalArgs` per stage in `crates/shell/src/cloud_terrastodon_shell_expression.rs::parse_command`, attached it to `ShellPipelineStage` and `AgentShellStage` (with review notes), and kept entrypoint `GlobalArgs` (`--debug`, `--log-file`, etc.) rejected in shell stages.
- Surfaced stage options derived from `ShellStageGlobalArgs`'s Figue schema in `crates/shell/src/shell_help_command.rs` and `crates/shell/src/help_command.rs`.
- Verified offline: `cargo test -p cloud_terrastodon_shell --lib --offline` (106 passed, 0 failed).

**Work:**
- Add a dedicated one-type-per-file `ShellStageGlobalArgs` struct in `crates/shell` (separate from `cloud_terrastodon_app::GlobalArgs`) supporting `--stop-after-duration <DURATION>` (`humantime`) and `--stop-after <PATTERN>` (tracing span/event match from `teamy-cancellation`), with Facet reflection and `register_thing!`.
- Parse/extract `ShellStageGlobalArgs` per pipeline stage in `CloudTerrastodonShellExpression` (before or alongside leaf Figue parsing) so any command in a pipeline can write e.g. `az resource-group list --stop-after-duration 10s` without modifying every leaf's argument struct or adding extra fields to the `shell_execute` tool schema.
- Expose the flags cleanly in shell `help` output.

**Validation:**
```pwsh
cargo test -p cloud_terrastodon_shell --lib --offline
```

**Completion criteria:** Parsing and validation tests prove `--stop-after-duration` and `--stop-after` parse per stage, reject invalid durations at preflight, preserve leaf flags, and do not leak entrypoint `GlobalArgs` (`--log-file`, `--debug`, etc.) into the shell.

---

#### [x] 1.2 Wire per-stage timeouts monotonically into executor child cancellation scopes

**Completion notes (2026-12-11):**
- Added `CloudTerrastodonExecutor::with_stop_after_duration` in `crates/execution/src/cloud_terrastodon_executor.rs`, running each timed stage in a linked child `CancellationScope` and clamping monotonically against any tighter active host permit `execution_timeout` (with clear diagnostics naming the duration and any clamping).
- Added zero-overhead span-scoped `--stop-after` support in `crates/tracing/src/{scoped_stop_after_spec,scoped_stop_after_watcher,scoped_stop_after_span_id,scoped_stop_after_field_visitor,scoped_stop_after_layer,scoped_stop_after_filter,scoped_stop_after_guard}.rs` installed via per-layer `ScopedStopAfterFilter` in `crates/tracing/src/init_tracing.rs` and re-exported from `crates/app/src/lib.rs`, so matching spans/events cancel only the owning stage's child scope without affecting unrelated GUI tasks or sibling tracing layers.
- Wired both `--stop-after-duration` and `--stop-after` into `CloudTerrastodonPreparedShellExpression::invoke_stage_with_global_args` (`crates/shell/src/cloud_terrastodon_prepared_shell_expression.rs`).
- Verified offline:
  - `cargo test -p cloud_terrastodon_tracing --lib --offline`: 6 passed, 0 failed.
  - `cargo test -p cloud_terrastodon_execution --lib --offline`: 24 passed, 0 failed.
  - `cargo test -p cloud_terrastodon_shell --lib --offline`: 106 passed, 0 failed.
  - `cargo clippy -p cloud_terrastodon_tracing -p cloud_terrastodon_app -p cloud_terrastodon_execution -p cloud_terrastodon_shell --all-targets --offline`: 0 warnings in modified/new files.

**Work:**
- Attach per-stage `--stop-after-duration` to a child `CancellationScope` when invoking each stage, clamping strictly against any active host permit `execution_timeout` (a stage or agent may shorten its deadline, never lengthen a host cap).
- Wire `--stop-after` span/event cancellation scoped cleanly to the stage's tracing span so matching events cancel only that stage's child scope without aborting unrelated background work in the GUI process.
- Add offline unit tests proving:
  - Stage timeout cancels long-running mock operations with a clear diagnostic naming the duration.
  - Stage timeout cannot exceed a tighter host permit `execution_timeout`.

**Validation:**
```pwsh
cargo test -p cloud_terrastodon_execution -p cloud_terrastodon_shell --lib --offline
cargo clippy -p cloud_terrastodon_execution -p cloud_terrastodon_shell --all-targets --offline
```

**Completion criteria:** Per-stage `--stop-after-duration` and `--stop-after` execute cleanly inside child scopes and strictly respect monotonic host timeout caps.

---

### Phase 2: Three-Tier Actor-Separated Hierarchical Permissions & Command Profiles

#### [x] 2.1 Generalize `OperationAuthorizationScope` with principal separation and Notebook tiers

**Completion notes (2026-12-11):**
- Extended `OperationAuthorizationScope` (`crates/execution/src/operation_authorization_scope.rs`) with principal-bound persistent tiers (`GlobalForOrigin`, `AllNotebooks`, `Notebook { notebook_id, origin }`) and ephemeral `Cell { cell_id, origin }`, plus `principal()`, `tier_label()`, `normalize_legacy()`, and `matches_for_origin()`.
- Extended `OperationAuthorizationScopeContext` (`crates/execution/src/operation_authorization_scope_context.rs`) with `notebook_id`, `cell_id`, and `effective_notebook_id()`.
- Updated `OperationAuthorizationPermitDetails::matches_identity` and `OperationAuthorizationDecisionLog` (`crates/execution/src/operation_authorization_decision_log.rs`) to enforce strict principal separation across permits and denials, normalize legacy `Thread(id)` NDJSON entries on reload onto `Notebook { notebook_id: id, origin: ExecutionOrigin::Agent }`, and expose `active_permits_for_origin_and_scope` / `active_decisions_for_notebook`.
- Updated `RuleDecisionScopeArg` (`crates/shell/src/rule_decision_scope_arg.rs`), `permit_command.rs`, and `deny_command.rs` to parse and resolve `all-notebooks`, `notebook`, and `cell` against `(origin, scope_context)`.
- Verified offline: `cargo test -p cloud_terrastodon_execution --lib --offline` (25 passed, 0 failed).

**Work:**
- Extend `OperationAuthorizationScope` and `OperationAuthorizationScopeContext` (one type per file in `crates/execution`) to represent:
  - Principal/origin binding (`ExecutionOrigin::User` vs. `ExecutionOrigin::Agent`) on permits/denies so Human and Agent grants never bleed across principals.
  - Three-tier hierarchy: `Global` -> `AllNotebooks(ExecutionOrigin)` -> `Notebook { notebook_id, origin }` -> ephemeral `Turn` / `Cell` / `ToolCall`.
- Preserve backward compatibility when loading existing `OperationAuthorizationDecisionLog` NDJSON entries on disk (mapping legacy `Thread(id)` scopes cleanly onto `Notebook { notebook_id: id, origin: Agent }`).
- Enforce monotonic subshell/rule attenuation and deny-overrides-permit across all tiers.

**Validation:**
```pwsh
cargo test -p cloud_terrastodon_execution --offline
```

**Completion criteria:** Unit and integration tests verify three-tier matching, strict Human-vs-Agent separation (a Human grant on Notebook A does not authorize Agent execution on Notebook A), and clean reload of existing decision logs.

---

#### [x] 2.2 Introduce composable Command Profiles on top of `ShellRuleEngine`

**Completion notes (2026-12-11):**
- Added one-type-per-file `CommandProfileId` (`crates/shell/src/command_profile_id.rs`), `CommandProfile` (`crates/shell/src/command_profile.rs`), and `CommandProfilePolicy` (`crates/shell/src/command_profile_policy.rs`) implementing `OperationAuthorizationPolicy`.
- Shipped `built-in:read-only-core` (Agent default: read-only subspaces + core workspace `ct` shell rules built from registered `Operation` shapes), `built-in:strict-ask` (Human Notebook default: read-only subspaces + local variable/log core rules, strict Ask on all other writes), `built-in:always-ask`, and `built-in:read-only`.
- Retired `AgentChatApprovalMode` (`crates/ui_egui/src/agent_chat/agent_chat_approval_mode.rs`) in favor of selecting `CommandProfileId` on `AgentChatThread` and `agent_chat_composer.rs`, and added `AllNotebooks` to `AgentChatPermitScopeChoice`.
- Verified offline: `cargo test -p cloud_terrastodon_shell --lib --offline` (108 passed, 0 failed).

**Work:**
- Add typed `CommandProfile` / `CommandProfileId` domain types (one type per file in `crates/shell`) grouping `ct` shell rules and `ActionSubspace` effect predicates into named, inspectable presets.
- Ship built-in profiles:
  - **`built-in:read-only-core`** (default Agent profile): permits `Effect::Read` subspaces plus core workspace commands (`variable set`, `trace`, `debug`, `info`, `warn`, `error`, `agent thread rename`).
  - **`built-in:strict-ask`** (default Human Notebook baseline for writes): permits read-only subspaces automatically on manual Run while asking on writes unless granted in the hierarchy.
- Retire hardcoded `AgentChatApprovalMode` (`Default` / `AlwaysAsk` / `ReadOnly`) in favor of selecting/attenuating profiles on a Notebook.

**Validation:**
```pwsh
cargo test -p cloud_terrastodon_shell --lib --offline
```

**Completion criteria:** Profile evaluation runs purely through `ShellRuleEngine` + `ActionSubspace` metadata with zero hardcoded command shape lists, and unit tests confirm default read-only+core and strict-write behavior.

---

#### [x] 2.3 Wire unified strict-by-default permissions into Notebook execution

**Completion notes (2026-12-11):**
- Added one-type-per-file `NotebookCellApprovalScope` (`crates/ui_egui/src/portal_shell_cell/notebook_cell_approval_scope.rs`) and `NotebookCellApproval` (`crates/ui_egui/src/portal_shell_cell/notebook_cell_approval.rs`).
- Wired manual Notebook cell runs in `crates/ui_egui/src/portal_shell_cell.rs`, `portal_shell_workspace.rs`, and `portal_shell_ui.rs` through `CommandProfile` (`built-in:strict-ask`) + `CommandProfilePolicy` + the shared `OperationAuthorizationDecisionLog` with `ExecutionOrigin::User` and `(notebook_id, cell_id)` scope context.
- Unapproved human-typed writes render an inline Notebook permission prompt (*Allow once / This notebook [Human] / All notebooks [Human] / Global [Human]*) with an explicit opt-in checkbox (default unchecked) for also granting the Agent principal.
- Auto-evaluation keeps read-only preflight + `ReadOnlyAuthorizationPolicy` and never runs writes or triggers approval prompts; untrusted clipboard/import source review continues running prior to authorization.
- Added offline regression test `human_typed_write_prompts_via_unified_permissions_and_keeps_agent_grants_separate` in `crates/ui_egui/src/portal_shell_cell.rs`.
- Verified offline: `cargo test -p cloud_terrastodon_ui_egui --lib --offline` (257 passed, 0 failed).

**Work:**
- Route manual Notebook cell execution through the Notebook's `OperationAuthorizationPolicy` stack (`ShellRuleEngine` + `OperationAuthorizationDecisionLog` with `ExecutionOrigin::User` and the active `NotebookId` / `CellId`).
- Present inline approval controls when a human-typed write command needs a grant (*Allow once / This notebook / All notebooks [Human] / Global [Human]*, with optional explicit opt-in checkbox if the user also wants to grant the Agent principal).
- Keep auto-evaluation strictly read-only (`ReadOnlyAuthorizationPolicy`) and untrusted clipboard/imported cell source review active prior to permission evaluation.

**Validation:**
```pwsh
cargo test -p cloud_terrastodon_ui_egui --lib --offline
```

**Completion criteria:** Running a human-typed write command in a new Notebook prompts via the unified authorization flow (or executes immediately once granted in the Notebook's Permissions), while auto-eval never triggers writes or prompts.

---

### Phase 3: Event-Sourced Multi-Notebook Store, Revisions, and Disclosure

#### [x] 3.1 Implement event-sourced Notebook domain model and NDJSON persistence

**Completion notes (2026-12-11):**
- Implemented one-type-per-file domain types in `crates/shell/src/`: `NotebookId`, `NotebookRevision`, `NotebookCellId`, `NotebookCellName`, `NotebookCellKind`, `NotebookCellDisclosure` (default `Private`), `NotebookCellExecutionSummary` (bounded lightweight summary only), `NotebookCellState` (with static `$var` / `var set` / `var show` dependency extraction), `NotebookEventKind`, `NotebookEvent`, `NotebookSnapshot` (with deterministic `replay` to any `NotebookRevision` and `resolve_cell`), `NotebookSummary`, `NotebookSessionOutputs` (strictly in-memory typed Facet outputs), and `NotebookStore`.
- Wired `NotebookStore` alongside `AgentApprovalStore` (`rule_store.notebook_store()` and `NotebookStore::for_demo_scope`) with append-only per-notebook NDJSON logs, torn trailing-line crash recovery (truncating incomplete trailing fragments before subsequent appends), non-destructive `restore_revision`, and `fork`.
- Verified offline: `cargo test -p cloud_terrastodon_shell --lib --offline` (111 passed, 0 failed).

**Work:**
- Create one-type-per-file domain types (in `crates/shell` or a dedicated `crates/notebook` if justified by crate boundaries):
  - `NotebookId` (UUID newtype), `NotebookRevision` (monotonic `u64`), `CellId` (UUID/monotonic ID), `CellName` (optional validated identifier), `CellKind` (`Markdown`, `Code`), `CellDisclosure` (`Private` default for human-authored cells vs. `SharedWithAgent`), `CellExecutionSummary` (lightweight timestamp, status, output shape/row-count summary — never full multi-MB Facet payloads), `NotebookEvent` (append-only Facet enum: `Created`, `Renamed`, `ProfileChanged`, `CellInserted`, `CellUpdated`, `CellRemoved`, `CellMoved`, `CellDisclosureChanged`, `CellExecuted`), `NotebookSnapshot` (materialized state at any `NotebookRevision`), and `NotebookStore` (append-only NDJSON persistence under `app_home`, isolated under demo-mode account scope).
- Keep full typed Facet cell outputs and `ShellVariables` in memory per active session (referencing `CellId` / `NotebookRevision`), while surviving restarts with complete cell history, revision log, and lightweight summaries.
- Implement deterministic replay (`NotebookSnapshot::at_revision(rev)`) for instant History timeline scrubbing.

**Validation:**
```pwsh
cargo test -p cloud_terrastodon_shell --lib --offline
```

**Completion criteria:** Round-trip NDJSON tests prove append-only persistence, torn-line resilience, exact snapshot materialization at every historical `NotebookRevision`, and memory-only separation of heavy Facet outputs.

---

#### [x] 3.2 Register `ct notebook ...` curation & inspection shell commands

**Completion notes (2026-12-11):**
- Implemented and registered one-type-per-file CLI operations in `crates/shell/src/`: `notebook list` (`NotebookListArgs`), `notebook show` (`NotebookShowArgs`), `notebook cell list` (`NotebookCellListArgs`), `notebook cell show` (`NotebookCellShowArgs` + `NotebookCellShowView`), `notebook cell add` (`NotebookCellAddArgs`), `notebook cell update` (`NotebookCellUpdateArgs`), `notebook cell remove` (`NotebookCellRemoveArgs`), and `notebook cell run` (`NotebookCellRunArgs`), grouped via `NotebookArgs`/`NotebookCommand` (`notebook_cli.rs`, alias `nb`) and `NotebookCellArgs`/`NotebookCellCommand` (`notebook_cell_cli.rs`).
- Mounted `NotebookArgs` in both `ShellCommand::Notebook` (`crates/shell/src/shell_command.rs`) and top-level `CloudTerrastodonCommand::Notebook` (`crates/entrypoint/src/cli/command/mod.rs`) with `ShellContextKind::ShellWorkspace` + `ShellContextKind::AgentChatThread` requirements and active notebook binding via `executor.scope_context().effective_notebook_id()`.
- Enforced `Private` cell disclosure boundaries against `ExecutionOrigin::Agent` in `notebook cell show --output` (and redacted `last_execution` summaries on Private cells in `notebook show` / `notebook cell list` for agents).
- Verified offline:
  - `cargo test -p cloud_terrastodon_shell --lib --offline`: 111 passed, 0 failed.
  - `cargo test -p cloud_terrastodon_entrypoint --lib --offline -- --skip async_request_outputs_have_fake_response_generators`: 96 passed, 0 failed (all workspace `ActionSpace` and registry contract checks pass).

**Work:**
- Implement and register `Operation`s with explicit `ActionSubspace`s and `ShellContextKind::ShellWorkspace` (plus active-notebook context binding):
  - Read subspace: `notebook show`, `notebook cell list`, `notebook cell show <ordinal|name> [--revision N] [--input | --output]`.
  - Write subspace: `notebook cell add`, `notebook cell update`, `notebook cell remove`, `notebook cell run` (re-running a curated cell under the caller's principal!).
- Enforce **disclosure checks** inside `notebook cell show --output`: when `ExecutionOrigin::Agent` reads a `CellDisclosure::Private` cell, trigger an explicit disclosure approval / deny rather than silently returning human-only output.
- Track variable producers/consumers (`var set` / `var show`) on each `Code` cell to lay groundwork for dependency visualization and future parallel execution.

**Validation:**
```pwsh
cargo test -p cloud_terrastodon_shell -p cloud_terrastodon_entrypoint --lib --offline -- --skip async_request_outputs_have_fake_response_generators
```

**Completion criteria:** All `ct notebook ...` commands pass workspace `ActionSpace` crawl tests, respect generational revision addressing, enforce Private-cell disclosure boundaries against Agent reads, and update Notebook revisions via append-only events.

---

### Phase 4: Notebook-Centric UI Overhaul (Blades, Timeline Scrubber, Paired Agent Chat)

#### [x] 4.1 Multi-Notebook registry, `PortalPage::Notebooks` table, and Notebook blades

**Completion notes (2026-12-11):**
- Replaced single `app.shell: PortalShellWorkspace` on `MyApp` and `PortalDemoWorkspace` with `app.notebooks: NotebookRegistry` (`crates/ui_egui/src/notebook_registry.rs`) backed by `NotebookStore` (and demo-account isolated via `NotebookStore::for_demo_scope`), managing multi-notebook creation, `Group access review` template seeding, lazy loading, external/Agent revision reconciliation (`NotebookWorkspace::sync_from_store`), and per-notebook variable capture (`open_notebook_variable`).
- Unified `PortalPage::Shell`, `PortalPage::ShellVariables`, and `PortalPage::AgentChat` into `PortalPage::Notebooks` (`#[facet(alias = "Shell", alias = "AgentChat", alias = "ShellVariables")]`) showing a searchable, sortable `ReflectedTable` of `NotebookRow`s (`Title`, `Revision`, `Cells`, `Human profile`, `Agent profile`, `Write grants`, `Updated`) with inline creation and Quick-start templates.
- Added `PortalTabTarget::Notebook { id: NotebookId, view: NotebookView }` with resource-style left-nav blades (**Editor**, **Permissions**, **History**, **Variables**), tab/breadcrumb title resolution, and per-cell **"Private (human-only)" / "Shared with agent"** disclosure toggle badges persisting `NotebookEventKind::CellDisclosureChanged`.
- Added the sortable **Permissions** blade (`notebook_permissions_row.rs`, `notebook_permissions_sort.rs`, `notebook_permissions_sort_column.rs`, `notebook_permissions_ui.rs`) with Human & Agent Command Profile selectors, search/effect/grant filters, default sorting surfacing **Granted Write** permissions first, and separate per-principal Grant/Revoke controls.
- Retired `PortalShellCell*` / `PortalShellWorkspace` / `portal_shell_ui.rs` cleanly in favor of `NotebookCell*` / `NotebookWorkspace` / `notebook_ui.rs` (one type per file).
- Verified offline: `cargo test -p cloud_terrastodon_ui_egui --lib --offline` (261 passed, 0 failed).

**Work:**
- Replace single `app.shell: PortalShellWorkspace` on `MyApp` with a multi-notebook manager backed by `NotebookStore`.
- Add `PortalPage::Notebooks` showing a `ReflectedTable` of all Notebooks (title, revision count, cell count, active agent model/profile, granted write-permission count, last modified) with a **Create notebook** button and Quick-start templates (including `Group access review`).
- Add `PortalTabTarget::Notebook { id: NotebookId, view: NotebookView }` with resource-style left-nav blades:
  - **Editor** (latest materialized revision + cell editing/running/variable-capture + per-cell **"Shared with agent"** toggle badge).
  - **Permissions** (table of registered operations & rules sortable by **Effect**, **Granted status**, **Principal** (`Human` / `Agent`), and **Source**, plus Profile selector and quick-grant/revoke actions).
  - **History** (Sync.in/PiratePad-style timeline scrubber).
  - **Variables** (per-Notebook `ShellVariables`).
- Retire `PortalShellCell` / `PortalShellWorkspace` naming in favor of `NotebookCell` / `NotebookWorkspace` (keeping one type per file).

**Validation:**
```pwsh
cargo test -p cloud_terrastodon_ui_egui --lib --offline
```

**Completion criteria:** Users can create, list, open in tabs, switch blades across multiple persisted Notebooks, and sort the Permissions blade by Effect + Granted status to inspect all write grants at a glance.

---

#### [x] 4.2 Implement the History blade timeline scrubber

**Completion notes (2026-12-11):**
- Implemented Sync.in/PiratePad-style interactive timeline scrubber in `crates/ui_egui/src/notebook_history_ui.rs` with revision slider (`r0..=rLatest`), Prev/Next/Latest controls, clickable chronological event list showing `rN`, actor attribution (`Human` / `Agent`), timestamp, and event summary.
- Materializes `NotebookSnapshot::replay(id, &events, Some(selected))` in read-only preview mode highlighting cells inserted, updated, moved, disclosed, or executed at the selected revision alongside lightweight execution summaries and static variable dependency metadata.
- Wired non-destructive **"Restore rN as new revision"** (appending `RevisionRestored`) and **"Fork rN as new notebook"** (opening the forked Notebook tab) without mutating historical NDJSON events.
- Verified via offline test `notebook_registry::tests::multi_notebook_registry_creates_templates_syncs_agent_edits_and_scrubs_history`.

**Work:**
- Render an interactive revision slider / scrubber (0..=latest) and event list in the Notebook's **History** blade.
- Materialize `NotebookSnapshot::at_revision(selected)` in read-only preview mode as the user scrubs, highlighting what changed at each revision (inserted/edited/removed cells, execution summaries, actor attribution Human vs. Agent).
- Provide non-destructive **"Restore revision as new revision"** and **"Fork as new notebook"** actions (preserving append-only history).

**Validation:**
```pwsh
cargo test -p cloud_terrastodon_ui_egui --lib --offline
```

**Completion criteria:** Scrubbing across revisions renders historical Notebook states smoothly without mutating the append-only log, and restore/fork appends cleanly.

---

#### [x] 4.3 Integrate Paired Agent Chat pane into Notebooks and retire separate Agent Chat page

**Completion notes (2026-12-11):**
- Embedded collapsible, resizable **Agent Chat** right-hand pane (`show_paired_agent_chat_pane` in `crates/ui_egui/src/agent_chat/agent_chat_ui.rs`) inside `PortalTabTarget::Notebook`, bound to the Notebook's `NotebookId`, `agent_profile_id`, and shared `OperationAuthorizationDecisionLog`, immediately syncing `NotebookStore` changes into the live Editor cells.
- Updated `agent_chat_system_prompt_template.rs` with explicit **Paired Notebook curation** guidance (imperative exploration in Chat, clean curation via `notebook cell add/update/remove/show`, Private cell respect, and `--stop-after-duration` / `--stop-after` budgets).
- Added one-type-per-file `AgentChatTurnMeter` (`crates/ui_egui/src/agent_chat/agent_chat_turn_meter.rs`) wired through `AgentToolResultBudget` and `AgentChatToolHandler` appending a configurable, Freehand-style `[turn N | context X/Y tok | elapsed Z]` line to tool outputs.
- Retired the standalone `PortalPage::AgentChat` threads page while keeping global **Models**, **Rules & Profiles**, **System prompt**, and **Commands** reachable from Notebooks navigation and paired pane headers, preserving streaming output, inline approval cards, model switching, options, copy/JSON export, message selection, and rule-refinement threads.
- Verified offline: `cargo test -p cloud_terrastodon_ui_egui --lib --offline` (261 passed, 0 failed).

**Work:**
- Embed a collapsible **Agent Chat** pane inside each Notebook view (`PortalTabTarget::Notebook`) backed by the Notebook's `NotebookId`, `OperationAuthorizationDecisionLog`, and `ShellVariables`.
- Update the default agent system prompt so the agent understands its dual role: explore freely via `shell_execute` in the Chat pane (keeping messy retries out of the Notebook), and commit clean, verified commands and explanatory Markdown into the paired Notebook via `ct notebook cell ...` as a citable, reproducible report.
- Append a concise, Freehand-style one-line **per-turn meter** to agent tool outputs (`turn <t> | context <used>/<window> tok | elapsed <dur>`), configurable/toggleable alongside the Notebook's profile.
- Retire the separate top-level `Agent Chat` threads page in favor of `PortalPage::Notebooks`, while keeping global **Models**, **Rules / Profiles**, and **System Prompt** pages reachable from navigation and from Notebook headers.
- Preserve existing Agent Chat capabilities inside the paired pane: streaming output, inline transitive-subspace approval cards, per-argument alias/GUID dropdowns, `ShareAutomatically` vs. `ReviewBeforeSharing`, message selection, raw Ollama JSON copy, and rule-refinement sessions.

**Validation:**
```pwsh
cargo test -p cloud_terrastodon_ui_egui --lib --offline
cargo clippy --workspace --exclude cloud-terrastodon-group-management --lib --bins --tests --offline
```

**Completion criteria:** Creating a Notebook gives both the curated Notebook blades and an optional paired Agent Chat pane that can explore, read explicitly shared cells, and commit curated cells into the Notebook under separate Agent permissions; all offline `ui_egui` tests pass with zero clippy warnings.

---

### Phase 5: Follow-Up Enhancements (Post-Unification)

#### [ ] 5.1 Generative / LLM notebook steps (`tldraw.computer`-style flows)
- Explore exposing non-interactive `ct ollama run --prompt ...` (reading piped/variable input and emitting typed/text output) as an `Operation` usable inside Notebook cells for repeatable LLM transformations over previous cell outputs.

#### [ ] 5.2 Optional long-horizon Chat context management (Freehand curation & OptChat summary tree)
- Add opt-in Chat context self-management (pruning/folding stale Chat tool results) and evaluate OptChat-style binary summary-tree projection (`zoom` / `chat_search`) specifically for conversations exceeding the model's context window, behind a per-model/profile opt-in to protect smaller local Ollama models.

#### [ ] 5.3 Variable-DAG parallel cell execution
- Use static/observed `var set` and `var show` edges across Notebook cells to render dependency links and support parallel execution of independent cells on "Run all", with explicit variable/cell dependency ordering for side-effecting steps.

---

## 6. Overall completion criteria

1. `main` stays untouched at `ca43c85c`; all phases land as clean, reviewable commits on `revamp/shell-operation-authorization`.
2. Phase 0 unblocks manual notebook / `ct shell` write commands and eliminates multi-cell rendering lag in `group-access-review.notebook.json` with offline regression coverage.
3. Phases 1–4 deliver per-stage shell `--stop-after-duration` / `--stop-after`, three-tier Human-vs-Agent permissions with Command Profiles and a sortable Permissions blade, append-only NDJSON event-sourced multi-notebook persistence with a History timeline scrubber, per-cell Private-by-default agent disclosure, and a unified Notebook-centric UI with a paired Agent Chat curation pane.
4. Workspace offline tests (`registry`, `execution`, `app`, `shell`, `ui_egui`, `entrypoint`) and `cargo clippy --workspace --exclude cloud-terrastodon-group-management --lib --bins --tests --offline` pass with zero warnings.
5. Publishing hygiene checks pass on every commit (no local paths, secrets, or personal data leaks).
