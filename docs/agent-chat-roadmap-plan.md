# Agent Chat, Provenance, Appearance, and Upstream Focus Roadmap

**Status:** Active (Planning / Handoff)
**Primary root:** `revamp/shell-operation-authorization` (parent `main` at `ca43c85c`)
**Last updated:** 2026-12-13

## Status markers
- `[ ]` Not started
- `[~]` In progress
- `[x]` Complete
- `[!]` Blocked (include exact blocker, last evidence, and unblock condition)

---

## 1. Purpose and Scope

This living plan captures:
1. The completed implementation batches committed on `revamp/shell-operation-authorization`.
2. Planned next features discussed in design sessions **without** implementing them yet:
   - **Phase 1:** Blind pipeline execution (`hide`), value provenance tracking, explicit gated disclosure (`show`), and embedded tool-result references in assistant replies.
   - **Phase 2:** Appearance settings screen with scored font discovery, readable font-name column, candidate-font sample previews (alphabet + IPA), and user-selected default font (superseding mixed bundled + OS fallback glyphs).
   - **Phase 3:** Minimal upstream `rust-windowing/winit` reproduction on a personal fork + permalinked issue/comment submission.

**Out of scope for this document:**
- Do not commit to `main` or push without explicit user confirmation.
- Do not execute Phases 1–3 until the user confirms starting them.

---

## 2. Completed Work on `revamp/shell-operation-authorization`

Earlier foundation commits on the branch:
- `55220cf9` multi-notebook blades, timeline scrubber, and paired Agent Chat
- `76c5b6a2` event-sourced `NotebookStore` and `ct notebook` curation commands
- `54921d07` three-tier principal-bound permissions and command profiles
- `7e929b05` per-stage `ShellStageGlobalArgs` cancellation controls
- `a7ab3918` unblock manual notebook writes and eliminate multi-cell lag

### [x] 0.1 Commit verified implementation batches

All six batches were verified offline (`cargo test --locked -p cloud_terrastodon_ui_egui --lib --offline`, `cargo test --locked -p cloud_terrastodon_azure_devops_types --lib --offline`, `cargo test --locked -p cloud_terrastodon_ollama --lib --offline`, Clippy, and `rustfmt`) and committed on `revamp/shell-operation-authorization`:

1. **`7dd9eb21` (Batch 1):** Ollama Windows loopback startup & running-model probe latency fix (`crates/ollama/src/ollama_running_model_list_request.rs`, `crates/ollama/src/ollama_server_start_request.rs`).
2. **`087ffda2` (Batch 5 — standalone schema fix):** Azure DevOps `AzureDevOpsAgentPoolReference::is_hosted: Option<bool>` (`crates/azure_devops_types/src/azure_devops_agent_pool_reference.rs`).
3. **`8715d563` (Batch 4 — standalone typography fix):** Host IPA font fallback for phonetic transcription rendering (`crates/ui_egui/src/portal_typography.rs`).
4. **`7a3e6547` (Coupled Batches 2, 3, 4 focus sync + min viewport, 5 Agent Chat UX/diagnostics/recovery, and 6 reflected approval builder):**
   - Runner context window plumbing (`num_ctx`), thread/model token defaults (`AgentModelDefaults`, `AgentChatThreadLimits`), unified `as --max-tokens` formatting (`crates/shell/src/as_command.rs`, `as_format.rs`, removing redundant `as_*_command.rs`), and cached notebook permissions sorting (`crates/ui_egui/src/notebook_permissions_cache.rs`, `crates/execution/src/operation_authorization_decision_log.rs`).
   - Notebook blade Agent Chat tab (`NotebookView::AgentChat`), orthogonal horizontal/vertical sidebar collapse (`sidebar_state.rs`, `sidebar_expansion_toggle.rs`), nav drag-to-split (`portal_navigation_drag.rs`), right-click split menus, and Alt-drag pane repositioning.
   - Windows startup keyboard focus sync workaround (`crates/ui_egui/src/windows_focus_sync.rs`, `app.rs`, `run_app.rs`, `crates/ui_egui/Cargo.toml`) and relaxed minimum viewport size (`320x240`).
   - Agent Chat composer auto-sizing and DPI-change scroll recovery (`agent_chat_composer.rs`), consistent `$ ` tool-command prompt prefix, full `DiagnosticReportView` + per-tool-call `AgentChatToolLogs` (`agent_chat_tool_logs.rs`), interrupted turn recovery, and empty final reply protection (`crates/ollama/src/ollama_pending_turn.rs`, `ollama_conversation.rs`).
   - Facet-reflected approval response builder with single **Submit** (`reflected_value_editor.rs`, `reflected_shape_editor.rs`, `agent_chat_*_draft.rs`, `agent_chat_pipeline_review.rs`, `agent_chat_pipeline_stage.rs`, `agent_chat_review.rs`, `agent_chat_deferred_permit_stage.rs`).

**Completion criteria:** All verified batches committed cleanly on `revamp/shell-operation-authorization`.

---

## 3. Confirmed Decisions and Constraints

- **Repo conventions (`AGENTS.md`):** One production struct/enum/trait per file in `snake_case`; no convenience-only parameter bags; explicit `use` imports; no `unwrap()`/`expect()` outside tests; keep `Facet` (not Serde) and `Jiff 1` (not Chrono).
- **Make invalid states unrepresentable:** Model user drafts and permission boundaries as strongly typed `Facet` enums rather than flat option bags or conflicting button permutations.
- **Zero-trust blind execution (`hide` / provenance / `show`):**
  - Piping a pipeline into `hide` marks the result hidden from the model so the agent can execute and transform data without seeing raw values.
  - Provenance must survive variables (`var set` / `var show`) and field projections (`select`, `map`, `where`, `limit`): projecting a `name: String` out of an `AzureResourceGroup` must still carry provenance back to `AzureResourceGroup` (similar to `figue`'s argument provenance) so raw strings cannot launder hidden data back to the model.
  - Hidden/tainted values cannot be re-shown to the agent without an explicit `show` command guarded by its own permission boundary.
  - Schema inspection (`shape`) remains a safe way for the agent to understand structure without loading raw values.
  - Future policy rules should be able to permit execution while withholding output, or permit disclosure only for values whose provenance excludes restricted source types.
- **Appearance & fonts (supersedes mixed-font fallback as the long-term direction):**
  - Current `portal_typography.rs` puts bundled `Allo Variable` / `Hack` first and verified OS IPA fonts (`Segoe UI` / `Consolas`) second, which mixes two typefaces inline whenever IPA glyphs appear.
  - Preferred solution: an **Appearance** settings screen with a font-scoring table showing:
    - Font name rendered in the **current UI display font** (always readable).
    - **Score** column from an explicit scoring function indicating why a font is picked/ranked.
    - **Sample text** rendered in **each candidate font**, including the full Latin alphabet and IPA symbols, letting the user pick a single cohesive default font.
- **Upstream issue etiquette:**
  - Always check contribution and AI policies before filing (`winit`: no AI restriction; `egui`: `CONTRIBUTING.md` allows AI-assisted reports if concise and human-owned).
  - Begin AI-drafted GitHub issues/comments with an explicit disclosure that the message is AI-written.
  - Always link code via exact commit-SHA GitHub permalinks (never floating branch URLs).
  - Before claiming an issue persists on upstream `master`, verify with a minimal standalone reproduction committed to a personal fork and link to it via permalink (no unsolicited PR needed).

---

## 4. Phase 1: Blind Execution (`hide`), Value Provenance, and Gated Disclosure (`show`)

### [ ] 1.1 Add value provenance metadata to `CliOutput` and `ShellVariables`

**Work:**
- Design a compact, `Facet`-friendly `ValueProvenance` type (one type per file in `crates/app` or `crates/shell`) recording:
  - Source operation / type identity (e.g. canonical operation name and root Facet type name such as `AzureResourceGroup`).
  - Visibility / disclosure state (`Visible`, `HiddenByPipeline`, `WithheldByPolicy`).
  - Optional tool-result or notebook-cell anchor ID so UI renderers can link back to the originating result.
- Attach provenance to `CliOutput` (and retain it inside `ShellVariables` and `ShellToolResults`).
- Define lattice/join rules when combining multiple values (e.g. joining two collections or building an expression from `$var` + literal):
  - `Hidden` / `Withheld` dominates `Visible` (monotone taint propagation).
  - Source sets union across inputs (`BTreeSet` of origin descriptors) so derived strings or projections keep every ancestor source type.

**Open questions to resolve before coding:**
- Should provenance live strictly at the `CliOutput` value level first (fast, uniform across every shell stage), or per-field inside projected records? *(Recommended assumption: start at `CliOutput` granularity with union-on-combine so `var set`, `select`, `map`, `where`, `limit`, `tool-result show`, and joins propagate taint with zero per-field serialization overhead, and keep the type extensible for field-level provenance later.)*

**Validation:**
```pwsh
cargo test --locked -p cloud_terrastodon_app -p cloud_terrastodon_shell --lib --offline
```

**Completion criteria:** Storing a hidden `CliOutput` in a variable and projecting a string field (`var show x | map name`) preserves both its `Hidden` marker and original source type provenance.

---

### [ ] 1.2 Implement the `hide` shell stage and enforce withholding in `AgentChatToolHandler`

**Work:**
- Add `HideCommand` (`crates/shell/src/hide_command.rs`), registered in `ShellCommand` and `AgentShellCommand` as read-only / core-permitted.
- Executing `... | hide` passes the `CliOutput` through intact (still stored in `ShellToolResults` and visible to the human in the UI/notebook) while marking its provenance `HiddenByPipeline`.
- Update `AgentChatToolHandler::review_output` (`crates/ui_egui/src/agent_chat/agent_chat_tool_handler.rs`) so any output whose provenance is hidden/withheld is **never** serialized into `model_text`:
  - Returns a concise blind-execution summary to the model (e.g. `The command succeeded. Result #N is hidden from the model; inspect its schema with \`tool-result show N | shape\` or reference it for the user.`).
  - Ensures `tool-result show N` preserves the hidden provenance of result `#N` on every downstream stage (`select`, `where`, `limit`, `as text`, `var set`) — **except** schema-only introspection (`shape`), which emits type metadata (`Vec<ShellShapeType>`) rather than data values.
- Teach the agent system prompt / tool description when to use `| hide` for large or sensitive datasets the model does not need to read.

**Validation:**
```pwsh
cargo test --locked -p cloud_terrastodon_shell -p cloud_terrastodon_ui_egui --lib --offline -- hide provenance
```

**Completion criteria:** An agent running `az resource-group list ... | hide` followed by `tool-result show 0 | select name` never receives raw resource group names in `model_text`, while `tool-result show 0 | shape` still returns type metadata and the local UI displays the full result to the human.

---

### [ ] 1.3 Implement the `show` shell stage with an explicit authorization boundary

**Work:**
- Add `ShowCommand` (`crates/shell/src/show_command.rs`) to explicitly request disclosure of a hidden/tainted pipeline result back to the model.
- Wire `show` into `AgentShellCommand` with **Ask-by-default** (interactive authorization required; never auto-permitted by the default read-only core profile), surfacing the value's provenance (origin operations/types, hidden reason) in the approval request card (`AgentChatPipelineReview`).
- Add provenance predicates to shell authorization rules (`crates/shell/src/shell_rule_expression.rs`) so users can author rules such as permitting `show` only when provenance does not include restricted source types (e.g. `AzureResourceGroup` or `EntraUser`), or permitting a command only when its pipeline ends in `hide` / stays withheld.

**Validation:**
```pwsh
cargo test --locked -p cloud_terrastodon_shell -p cloud_terrastodon_ui_egui --lib --offline -- show_command
```

**Completion criteria:** Piping a hidden result into `| show` triggers an explicit approval prompt displaying the value's provenance; approving clears the hidden gate for that disclosure, and denying keeps the result private.

---

### [ ] 1.4 Support embedded tool-result and notebook references in assistant replies

**Work:**
- Define a lightweight syntax (or fenced block / inline token such as `{{tool-result:0}}` or a structured markdown directive) that the assistant can include in its final reply to present a local tool result or notebook cell directly to the human without echoing rows through its context window.
- Render referenced `AgentChatToolResult` items inline inside `show_markdown` / `agent_chat_transcript.rs` (reusing existing table/tree/preview renderers), including results that were hidden from the model or exceeded the model's token budget.
- Guard against invalid or missing indices cleanly (render as plain text/inline notice without panicking).

**Validation:**
```pwsh
cargo test --locked -p cloud_terrastodon_ui_egui --lib --offline -- agent_chat_transcript agent_chat_ui_tests
```

**Completion criteria:** An assistant reply referencing a hidden or too-large tool result renders the live local table/preview inline for the user while the model never sees the underlying rows.

---

## 5. Phase 2: Appearance Settings & Scored Font Picker

### [ ] 2.1 Implement candidate font discovery and scoring

**Work:**
- Extend typography discovery beyond hardcoded fallback paths (`crates/ui_egui/src/portal_typography.rs` + dedicated one-type-per-file modules for font candidate, font score, and appearance preferences).
- Enumerate bundled fonts (`Allo Variable`, `Hack`) plus installed OS fonts (Windows `%WINDIR%\Fonts` and per-user `%LOCALAPPDATA%\Microsoft\Windows\Fonts`, plus standard Linux/macOS font directories).
- Implement an explicit, inspectable `FontCandidateScore` combining:
  - Basic Latin / ASCII + common technical punctuation coverage.
  - IPA phonetic block coverage (matching the phonetic inventory tested in `portal_typography.rs`).
  - Family role suitability (Proportional vs Monospace detection).
  - Preference bonus / tie-breakers.
- Compute default proportional and monospace selections from the highest-scoring coherent font (or user override) so normal text and IPA symbols render from one cohesive font rather than mixing two typefaces inline.
- Cache font discovery/scoring off the hot draw path (never probe disk every frame).

**Validation:**
```pwsh
cargo test --locked -p cloud_terrastodon_ui_egui --lib --offline -- portal_typography
```

**Completion criteria:** Discovery returns scored font candidates deterministically without per-frame I/O, and selecting a candidate updates `egui::FontDefinitions` cleanly without missing-glyph tofu boxes for Latin or IPA.

---

### [ ] 2.2 Build the Appearance settings screen with scored font table and dual-font preview

**Work:**
- Add an **Appearance** portal page (`PortalPage::Appearance` or under Settings) displaying separate or filterable tables for Proportional and Monospace fonts.
- Table columns:
  1. **Font name** — rendered in the **active UI display font** so every candidate's name stays legible regardless of the candidate font's glyphs.
  2. **Score** — numeric score plus concise coverage summary (e.g. Latin + IPA coverage) and an indicator showing which font is currently active / auto-picked.
  3. **Preview** — sample text rendered in **that candidate font** (lazy-loaded on demand into `egui` font families for visible rows so memory stays bounded), showing the full alphabet, digits, punctuation, and an IPA phonetic sample.
  4. **Action** — button/radio to set as default (plus a "Reset to auto (highest score)" control).
- Persist the selected font preference in app config so it survives restarts.

**Validation:**
```pwsh
cargo test --locked -p cloud_terrastodon_ui_egui --lib --offline -- appearance
```

**Completion criteria:** User can inspect font scores, read every font name in the active UI font, visually compare alphabet + IPA sample text rendered in each candidate font, and set/reset the default font.

---

## 6. Phase 3: Upstream `rust-windowing/winit` Repro & Issue Submission

### Audited Upstream State
- **`rust-windowing/winit`** `master` @ `43be5ecb58c4403c35914489266d3321ed1c5e7d`
  - Existing issue [#4586](https://github.com/rust-windowing/winit/issues/4586) + PR [#4587](https://github.com/rust-windowing/winit/pull/4587): hidden + maximized window startup leaves `GetFocus() == NULL`.
  - **No existing issue** for the separate `WM_CHAR`/`WM_SYSCHAR`/`WM_DEADCHAR`/`WM_SYSDEADCHAR` `ProcResult::Value(0)` overwrite in `event_loop.rs` causing `MessageBeep(0)` on every keystroke whenever any Win32 window is active with `GetFocus() == NULL` (including triggers unrelated to `#4586`, such as `#4345`).
  - Contribution policy: no AI/LLM restriction in `CONTRIBUTING.md`, `README.md`, or templates. Template `.github/ISSUE_TEMPLATE/bug_win32.yml` asks for Description, Windows version (`ver`), and Winit version.
- **`emilk/egui`** `main` @ `8eb1d277db1811d96594f6dad394df57683c1e04`
  - Closest open issue: [#4468](https://github.com/emilk/egui/issues/4468). `CONTRIBUTING.md` allows AI-assisted issues when concise and owned by the human author.
- Verified Windows version: `Microsoft Windows [Version 10.0.26300.10251]`.

### [ ] 3.1 Verify live on `winit` `master` with a minimal standalone repro on personal fork

**Work:**
- Clone or update `winit` locally at `43be5ecb58c4403c35914489266d3321ed1c5e7d` (or latest `master`).
- Add a minimal standalone example/binary reproducing:
  1. Hidden + maximized startup (`with_visible(false).with_maximized(true)` -> `set_visible(true)`) printing `GetForegroundWindow`, `GetActiveWindow`, and `GetFocus` after show and after clicking inside the window.
  2. Typing normal letter keys and Backspace to observe `MessageBeep(0)` triggered by `DefWindowProcW(WM_SYSCHAR)` when `result` is clobbered back to `ProcResult::DefWindowProc(wparam)`.
- Push the repro branch/commit to the user's personal GitHub fork and capture its exact commit permalink.
- Fill the fork permalink into the AI-disclosed drafts and confirm with the user before submitting:
  1. New issue on `rust-windowing/winit` for the `event_loop.rs` `ProcResult::Value(0)` overwrite.
  2. Concise comment on `rust-windowing/winit#4586` with the Win32 state observations and `eframe` trigger note.

**Completion criteria:** Repro confirmed live against current `winit` `master`, fork permalink embedded, and user explicitly approves before any GitHub post is submitted.

---

## 7. Overall Completion Criteria & Handoff Notes

- **Orienting a fresh agent / thread:** Point the new thread at `git log -n 10 --oneline`, `AGENTS.md`, and this file (`docs/agent-chat-roadmap-plan.md`). Together they cover committed architecture, confirmed design decisions, and the exact next work items.
- **Validation command baseline:** Run `cargo test --locked --offline` and `cargo clippy --locked --offline` on affected crates.
