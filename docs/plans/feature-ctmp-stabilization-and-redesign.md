# Feature CTMP Stabilization & Redesign Plan

**Status:** Active  
**Primary root:** Repository root (`.`), working branch `feature/ctmp`  
**Starting checkpoint:** `eb0adcf958fbe251339fe70165a4d974e0235167`  
**Companion fork checkout (local dev override):** `../figue` on `teamy-main` (`a310c4ee6`, `teamy-figue 6.0.0-rc.10`)  
- **Last updated:** 2026-12-16 (all Track 2 specs grilled, preflight-audited by Astra + SubQ + Claude, and locked)

## Status markers
- `[ ]` Not started
- `[~]` In progress
- `[x]` Complete
- `[!]` Blocked (include exact blocker, last evidence, and unblock condition)

---

## 1. Purpose and scope

Stabilize the 44-commit `feature/ctmp` sprint (`79292170..eb0adcf9`) into a fast, lint-clean, trustworthy daily driver (**Track 1**), then design and build the next architectural layer through explicit state-machine specs before coding (**Track 2**).

### In scope — Track 1 (Immediate Stabilization; zero open design questions)
1. **Local `teamy-figue` positional-enum `--help` fix:** print enum variants in terminal help for positional enum arguments (fixing `get-path` and future `tutor`), consumed via local `[patch.crates-io]` while deferring crates.io publication until Track 1–2 settle.
2. **Clippy & hygiene gate restoration:** fix the blocking Clippy violations that slipped in because `check-all.ps1` was not run (`type_complexity`, production `.unwrap()`, unchecked persisted-data indexing, disallowed `tokio::try_join!`), delete dead `tool-result context-*` / `OllamaContext` / duplicate `agent thread rename`, and remove the accidental personal-project line from the shipped system prompt.
3. **Zero render-thread disk I/O:** remove every synchronous disk read, NDJSON replay, and lock acquisition from `egui::Ui` draw paths; eliminate the untracked 3-second background catalogue polling thread; fix quadratic `.ndjson` growth and per-pixel slider journal writes.
4. **P0 security, authorization, and state-machine fixes:** fix `as --max-tokens <N>` override clamping, port the 27 deleted behavioral tests from `agent_chat_tool_handler_tests.rs`, enforce agent chat read scoping and withheld-reason redaction, fix stacked-policy 1-use permit burn, lock `decision-log.ndjson`, fix deferred-commit steer races and cancellation classification, port `OllamaConversation` resilience guards, and harden Vox window rendezvous.
5. **High-friction daily-driver UX truth fixes:** fix false `"· Truncated for model"` badges, persist 1-frame vanishing errors across all 5 call sites, release `ChatDraftLock` on tab/view exit, make `OperationPage` per-tab, restore visible system prompt and Chats `Created` column, fix stuck revision/tab navigation state, and stop layout jitter in live timers and the activity bar.

### Out of scope for Track 1 (Explicitly deferred to Track 2 `/grill-me` specs)
- **Do NOT add ad-hoc permission hacks or bespoke one-off commands in Track 1.** Capability ownership, pipeline-input authorization, `open`/`read`/`substring`, `repo`/`get-path` redesign, reflected UI control, expression-driven left navigation, and companion desktop-app / audio state machines wait for explicit Track 2 design specs before implementation.
- **Do NOT publish `teamy-figue` yet.** Hold off publishing until we have inspected the fix live and collected any additional Figue changes from Track 1–2 so we avoid double publishes.
- **Do NOT commit directly to `main` or modify unrelated local worktrees.** All Cloud Terrastodon work stays on `feature/ctmp`; Figue work stays on a feature branch off `teamy-main`.
- **No live Azure, Azure DevOps, or network calls in automated tests.**

---

## 2. Confirmed decisions and constraints

### Architecture & design intent (captured from user review)
- **Zero render-thread disk I/O is a hard invariant:** `egui::Ui` draw paths must read cached in-memory snapshots updated asynchronously off the UI thread, never hit disk or acquire cross-process file locks synchronously.
- **Hold off publishing `teamy-figue`:** use a local `[patch.crates-io]` override pointing at the sibling `figue` checkout during development per [docs/UPDATING_FACET.md](../UPDATING_FACET.md), verify live in CT, and batch any follow-up Figue tweaks before cutting a registry release. Remove the local patch and pin the published version before releasing CT.
- **Strip unrelated personal-project references from shipped prompts:** `"where is the SFM source code?"` in `crates/shell/src/agent_chat_system_prompt_template.rs` was a voice slip (Super Factory Manager) and must be removed immediately.
- **Composable shell primitives over one-off commands (Track 2):**
  - CT's source checkout is Cloud Terrastodon's repo, not the agent's repo (`agent repo` is the wrong namespace).
  - Instead of bespoke `agent repo read`, design generic composable primitives: `open <path>` returning a file handle in `ShellVariables` (governed by file permissions), piped into `read` (lines/chars/bytes) and polymorphic `substring` (in-memory strings + seekable handles with explicit variable-encoding semantics).
  - Re-evaluate whether `get-path` / `AppDir` should stay an enum or become a trait over unit types (especially if runtime-configured paths like the repo checkout are fallible on machines without a local checkout).
- **Figue `--help` enum discoverability:** closed-set CLI arguments (`get-path`, future `tutor`) must enumerate all accepted values directly in `--help` via Figue reflection, never opaque strings validated afterward.
- **Expressive authorization over `ask_by_default` crutches (Track 2):**
  - Support caller-relative predicates in rule evaluation (e.g. matching target chat parameter against active caller chat).
  - Support Cap'n Proto-style resource capability/ownership tracking (if Chat 1 creates Draft A and Chat 2 creates Draft B in a shared bucket, Chat 1 can edit/commit Draft A without touching Draft B).
  - Capture pipeline inputs alongside Figue positional/named parameters in authorization requests, and track variable provenance (`ValueProvenance`).
- **Do NOT artificially restrict reflected UI state (Track 2):** agents should be able to inspect and drive live UI state including scroll offsets and hover/focus (e.g., *"scroll halfway down the list"*). Pair Facet-reflected per-tab UI state (excluding pure GPU/render caches) with Omnibar shell expressions (`... | table --search ...`) and expression-driven, mod-contributed left-navigation entries returning icons/targets.
- **Primary lifecycles as explicit state machines (Track 2):** audio volume/gain, pause/resume, interruptibility (reporting where playback stopped), and **attach-to-running desktop `Teamy Transcriber` / `Teamy TTS` vs. spawn-on-demand** (detaching cleanly without terminating the user's open desktop app) are primary cases, not afterthought edge cases.

### Engineering & delegation invariants
- Follow [AGENTS.md](../../AGENTS.md) and `teamy-docs/src/teamystyle.md`: one type per file, no `serde`/`chrono`, no `.unwrap()`/`.expect()` outside tests, no `tokio::try_join!`/`futures::try_join!`, explicit `use` imports, `#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]` on wire models.
- **Never delete behavioral tests during a refactor** without porting their assertions onto the replacement engine first.
- **Build-speed, batching & disk-space discipline:** workers must batch related edits before compiling/testing (never running 1-test-at-a-time edit→relink loops on heavy crates where each test relink costs 30–45s), iterate with fast targeted checks (`cargo clippy -p <crate> --no-deps --all-targets -- -D warnings` and focused package tests) using consistent feature flags rather than looping workspace-wide `--all-features` builds, and reserve workspace-wide validation for phase gates. Never run broad `cargo fmt` inside a single-crate worker when baseline files have pre-existing formatting drift; format only the modified files.
- **Supervision split & Maestro discipline (survives compaction):**
  - **Orchestrator / Maestro (Antigravity):** owns plan maintenance, `/grill-me` design specs, multi-model preflight design reviews (Astra + SubQ + Claude), tightly scoped worker prompts (including Makepad `relax` fast-loop instructions where appropriate), **mandatory critical diff review of every worker output** (never trusting delegated agents not to make subtle architectural or invariant mistakes), authoritative `./check-all.ps1` / Cargo verification gates, and coherent `git commit` batches.
  - **Heavy feature/refactor & deep-review worker (Astra via `codex exec`):** GPT 6.3 Astra for complex multi-file Rust/UI/state-machine implementations and deep architectural/security reviews (`codex exec -C <repo> -s read-only` for reviews; `--approve-for-me` for edits). Always use Codex for GPT models—never route GPT through Pi.
  - **Guarded large-context & alternative-perspective workers (Pi via `pi --safe-delegate --no-mcp --mode json --name ...`):**
    - `subq/subq-savant-1.4` (4M context window) for broad cross-crate consistency audits and well-scoped implementation slices (pass key spec/context files via `@file` or loosen Pi's read-chunk limits if needed so SubQ can accrete whole files easily).
    - `opencode-go/claude-haiku-5-5` (1M context window) and `opencode-go/deepseek-*` for alternative-family design critiques and bounded surgical tasks.
    - Follow the `agent-delegation` skill strictly (named session, `--mode json`, closed/piped stdin, never `-ne`).
  - **Makepad `relax` development acceleration:** Use the release `relax` binary built from the PR [#1623](https://github.com/makepad/makepad/pull/1623) branch (documented in [makepad-relax-compatibility.md](../makepad-relax-compatibility.md)) for fast inner-loop `relax check <pkg>` and `relax test --allow-c <pkg> --lib` iteration. Always tell delegated workers explicitly how and when to invoke `relax` (note: `pi --safe-delegate` requires `relax`/`relax.exe` in `teamy-command-guard.ts` before invoking it directly), while keeping `cargo clippy --offline --locked ... -- -D warnings` and `./check-all.ps1` as the final slice/phase gates.

---

## 3. Open questions (resolved in Track 2 specs; pending multi-model preflight)

All four original Track 2 design areas have been grilled and specified:
1. **Authorization v2:** Resolved in [authorization-engine-v2-spec.md](authorization-engine-v2-spec.md) (`CallerPrincipal`, `ExpressionSurface`, Hybrid Level 1+2 capabilities evaluated solely in `ShellRuleExpression`, structured `pipeline_input`, Hybrid `ValueProvenance` + strict non-interference + `declassify`, narrow `teamy-figue` provenance API, and unified typed `ReviewResponseDraft`).
2. **Composable Shell I/O:** Resolved in [composable-shell-io-spec.md](composable-shell-io-spec.md) (top-level `repo`, infallible `AppDir` + fallible `get-path repo`, pure `path join`, lexical `scope push`/`pop` + close-on-drop handles, zero default agent auto-permits on absolute-path `open`, lazy UTF-8 `FileTextIndex`, `tutor <Topic>`, thin built-in vs. user prompt with independent revision dates + split-view UI, CLI-controllable context meter).
3. **Reflected UI & Navigation:** Resolved in [reflected-ui-omnibar-spec.md](reflected-ui-omnibar-spec.md) (HTTP GET Omnibar + Power Query Studio editor vs. HTTP POST embedded `ActionCell` / parameterized preflight notebook cells, Chrome-vs-Content Ratatui-style `UiNode::Split`, independent per-tab `TabUiState` + `ui tab *`, async `NavEntrySpec`/`NavEntrySnapshot`, and 3-tier CTMP guest UI + dual AccessKit/disclosure `PaneSemanticsSnapshot`).
4. **Companion Apps & Audio Playback:** Resolved in [voice-companion-ctmp-spec.md](voice-companion-ctmp-spec.md) (always CT-owned multi-mod `ProviderDaemonPool`, pure generic schema-driven `CtmpCall` Vox RPC, `PlaybackSession` + `LivePlaybackHandle` with exact spoken-offset `PlaybackInterruption`, `Teamy Transcriber` `UtteranceTimeline` `Exact` vs. `Bounded`, and stage-ordered resilient streaming pipelines).

*Any high-signal architectural gaps or edge cases raised during the multi-model preflight conference (Astra + SubQ + Claude) will be surfaced for a final tightening grill before Track 2 code execution begins.*

---

## 4. References

- Repo conventions & validation: [AGENTS.md](../../AGENTS.md), [check-all.ps1](../../check-all.ps1), [.clippy.toml](../../.clippy.toml)
- Facet/Figue local patching & release rules: [docs/UPDATING_FACET.md](../UPDATING_FACET.md)
- Existing CTMP / Agent Chat / Notebook plans: [docs/ctmp-implementation-plan.md](../ctmp-implementation-plan.md), [docs/agent-context-and-window-control.md](../agent-context-and-window-control.md), [docs/agent-chat-roadmap-plan.md](../agent-chat-roadmap-plan.md), [docs/plans/notebook-composition.md](notebook-composition.md)
- Historical test reference for porting deleted behavioral tests: `git show 45e6c457^:crates/ui_egui/src/agent_chat/agent_chat_tool_handler_tests.rs`
- Phase 2.1 prior-art references (inspect before grilling): Cap'n Proto (capability passing, confinement, attenuation), Veilid (Rust Cap'n Proto / capability patterns), and Figue (`figue` value provenance tracking across CLI args, env, config files, and defaults).
- Build-iteration acceleration side-track: Makepad `relax` Rust JIT `linkme` compatibility (verify against latest upstream `makepad` `work` branch, reproduce via capability-lab regression tests, and prepare upstream issue + PR so Cloud Terrastodon can iterate faster with `relax`).

---

## 5. Track 1 — Immediate Stabilization Phases

### [x] 1.1 Fix positional enum `--help` in `teamy-figue` and wire local dev patch

**Completion notes (2026-12-15):**
- Implemented in sibling `figue` checkout on branch `feat/teamy/positional-enum-help` at commit `1ef8e7d` (`figue/src/help.rs`, `figue/tests/integration/help.rs`): positional enum arguments now print `[Required]` / `[Default: ...]` and a wrapped `[possible values: ...]` line.
- `figue` tests passed (`cargo test --all-features -- --test-threads=1`: 511 unit, 253 integration, 14 pathbuf, 2 runtime, 30 doctests) and `cargo clippy -p teamy-figue --lib -- -D warnings` passed.
- Wired coherent 17-crate local `[patch.crates-io]` family override in root `Cargo.toml` (matching clean `facet` `f570b6e2e` and `facet-format` `1f4ea72` release commits) so `cargo tree --offline --locked -i teamy-facet-core` and `-i teamy-figue` resolve a single local identity (`Cargo.lock` diff strictly 34 removed registry `source`/`checksum` lines).
- Verified live binary output: `cargo run --offline --locked --bin cloud_terrastodon -- get-path --help` prints `[possible values: commands, imports, processed, temp, config, tenants, work-items]`. Publication intentionally deferred until Track 1–2 settle.

**Delegation:** Pi (`--safe-delegate`) in the sibling `figue` checkout (can run in parallel with Phase 1.2 in CT).

**Work:**
- Create a feature branch in `../figue` from `teamy-main` (`a310c4ee6`).
- Update terminal help rendering in `figue/src/help.rs` (`write_arg_help_with_names`, positional branch around lines 2908–2913) so positional arguments whose `cli_value_schema().enum_variants()` is `Some(variants)` display their accepted values clearly (matching named enum options at lines 2938–2939 and HTML help at lines 1345–1352).
- Add focused unit/snapshot regression tests in `figue` covering required and optional positional enums.
- Add a temporary local `[patch.crates-io]` override for `teamy-figue` in Cloud Terrastodon's root `Cargo.toml` per [docs/UPDATING_FACET.md](../UPDATING_FACET.md), refresh `Cargo.lock` once, and verify `cargo tree --offline --locked -i teamy-figue` resolves a single local identity.
- Do **not** publish `teamy-figue` yet; record the local override clearly so it is replaced by a published pin before CT release.

**Validation:**
```pwsh
# In ../figue:
cargo clippy --all-targets -- -D warnings
cargo test --all-features -- --test-threads=1

# In Cloud Terrastodon:
cargo tree --offline --locked -i teamy-figue
cargo run --quiet --locked --bin cloud_terrastodon -- get-path --help
```

**Completion criteria:** `ct get-path --help` lists all `AppDir` variants (`Commands`, `Imports`, `Processed`, `Temp`, `Config`, `Tenants`, `WorkItems`), `figue` tests and Clippy pass, and `Cargo.lock` shows a single `teamy-figue` identity with no unrelated dependency churn.

---

### [x] 1.2 Restore workspace Clippy gate, remove production panics, and strip dead/accidental code

**Completion notes (2026-12-15):**
- Added `./check-all.ps1` gate instruction to `AGENTS.md`, added `RuntimeIntoSharedFn` in `crates/registry`, removed production/example `.unwrap()` calls (`operation_page.rs`, `foreign_shape.rs`, `rain_gauge.rs`), made persisted-data indexing bounds-safe (`durable_chat.rs`, `durable_review.rs`, `chat_binding.rs`), replaced `tokio::try_join!` with `CloudTerrastodonExecutor::join2` (`provider_session.rs`, `stream_pipeline.rs`), removed dead `tool-result context-*` commands and `ShellToolResults.context`, removed accidental `SFM` system-prompt line, added `keywords`/`categories` workspace inheritance on `crates/ctmp/Cargo.toml` and `crates/mods/Cargo.toml`, and cleared surfaced Clippy warnings across `mods`, `bmc_helix_types`, `ollama`, `ollama_types`, `azure_devops`, `azure_devops_cli`, `entrypoint`, `shell`, and `ui_egui`.
- Validation passed: strict Clippy across workspace crates (excluding pre-existing broken `examples/group-management`), 474 lib tests (`registry` 11, `shell` 164, `ui_egui` 299), and full `cloud_terrastodon` binary build.

**Delegation:** Pi (`--safe-delegate`) in Cloud Terrastodon, reviewed by Orchestrator before commit.

**Work:**
- Fix `crates/registry/src/thing.rs:25` (`clippy::type_complexity` via a named function-pointer `type` alias).
- Remove production/example `.unwrap()` calls:
  - `crates/ui_egui/src/operation_page.rs:227`
  - `crates/shell/src/foreign_shape.rs:155`
  - `crates/ctmp/examples/rain_gauge.rs:92`
- Eliminate unchecked slice/vec indexing on persisted data:
  - `crates/ui_egui/src/agent_chat/durable_chat.rs:542, 950`
  - `crates/ui_egui/src/agent_chat/durable_review.rs:54`
  - `crates/shell/src/agent_chat/chat_binding.rs:65-99`
- Replace disallowed `tokio::try_join!` calls (`crates/shell/src/provider_session.rs:180`, `crates/shell/src/stream_pipeline.rs:443, 447`) with cooperative scoped joins (`execution::join2` or explicit linked child scopes that cancel and drain required work).
- Remove dead/duplicate commands and accidental prompt text:
  - Delete dead `tool-result context-{list,show,remove,add}` commands (`crates/shell/src/tool_result_command.rs:20-27`), unused `ShellToolResults.context`, and dead `OllamaContext` / `OllamaToolOutcome` (`crates/ollama/src/ollama_context.rs`), updating `docs/agent-context-and-window-control.md` accordingly.
  - Remove duplicate `agent thread rename` (keeping `agent chat rename`).
  - Remove the accidental `"where is the SFM source code?"` line from `crates/shell/src/agent_chat_system_prompt_template.rs:7`.
- Fix any remaining workspace Clippy warnings surfaced once `crates/registry` passes so `check-all.ps1` is green again.

**Validation:**
```pwsh
./check-all.ps1
cargo test --lib -p cloud_terrastodon_registry -p cloud_terrastodon_shell -p cloud_terrastodon_ctmp -p cloud_terrastodon_mods
```

**Completion criteria:** `./check-all.ps1` (Serde check, workspace `cargo check`, `cargo fmt`, and `cargo clippy --workspace --all-targets --all-features -- -D warnings`) exits 0 cleanly, zero dead `tool-result context-*` commands remain registered, and no `SFM` reference exists in shipped prompts.

---

### [x] 1.3 Eliminate all synchronous render-thread disk I/O and background lock storms

**Completion notes (2026-12-15):**
- Implemented via Astra (`codex exec`) and diff-audited across 42 files (`+2126/-1129`, plus `crates/ui_egui/src/background_load.rs`):
  - Notebooks, Chat Permissions (`decision-log.ndjson`), Chat Limits (`policy`/`usage`), System Prompt template, chat mutations/exports, Window Control actions, Operation pages, and Mod catalogue all load and refresh asynchronously via `tokio::task::spawn_blocking` with cached snapshots and metadata/revision invalidation.
  - Unified `app.mods` and `app.mod_tabs` onto one shared cached catalogue and eliminated the unconditional 3-second OS-thread polling storm (`std::thread::spawn`).
  - Limits `DragValue` edits now persist on release / focus loss instead of per-pixel drag.
  - `ChatStore` uses a bounded projection cache with file metadata + byte-offset tail seeking (zero journal bytes read when idle). `ChatProgress::RequestMetadata` replaces full `OllamaChatBody` snapshots on new writes (98.17% payload reduction on 8 image turns: `404,148 -> 7,404` bytes; linear journal growth) while retaining backward-compatible reconstruction for legacy logs.
  - Foreign invocations reuse their admission `Store` snapshot; `mod add` reuses verified staged hashes while retaining fresh admission verification.
- Validation passed: `cargo clippy --offline --locked -p cloud_terrastodon_mods -p cloud_terrastodon_shell -p cloud_terrastodon_ui_egui --no-deps --all-targets -- -D warnings` (0 warnings) and `cargo test --offline --locked --lib -p cloud_terrastodon_mods -p cloud_terrastodon_shell -p cloud_terrastodon_ui_egui` (470 passed, including 7 new regression tests for idle zero-read frames, pointer-drag single commit, tail seek, and linear image-turn journal growth).

**Delegation:** Astra (`codex exec`) for the UI/store async caching refactor, reviewed carefully by Orchestrator (`git diff` + headless multi-frame test verification).

**Work:**
- Remove every synchronous disk read / NDJSON parse / OS lock acquisition from `egui::Ui` draw paths:
  - `crates/ui_egui/src/notebook_ui.rs:356` (`NotebookWorkspace::sync_from_store` / `notebook_workspace.rs:154`) and `notebook_ui.rs:189` (`store.list()` inside menu)
  - `crates/ui_egui/src/agent_chat/agent_chat_composer.rs:420-422` (`OperationAuthorizationDecisionLog::open_shared()`)
  - `crates/ui_egui/src/agent_chat/durable_chat.rs:266, 540, 732` (`rules.load()`, full store/history loads, per-frame token re-estimation)
  - `crates/ui_egui/src/agent_chat/agent_chat_prompt_ui.rs:135` (`store.load()`)
  - `crates/ui_egui/src/window_control.rs:113, 155, 157`
  - `crates/ui_egui/src/operation_page.rs:281`
  - `crates/ui_egui/src/notebook_cell.rs:1245, 1291`
- Feed UI views from cached snapshots invalidated/updated on explicit mutations or background refresh tasks (never blocking `update()`/`show()` on filesystem I/O).
- Unify `app.mods` and `app.mod_tabs` onto one shared cached mod-catalogue state; eliminate the untracked 3-second `std::thread::spawn` polling loop (`crates/ui_egui/src/portal_navigation.rs:111-115`, `crates/ui_egui/src/mod_manager.rs:108-117, 503`).
- Stop quadratic `.ndjson` growth in `ChatProgress::Requested` (avoid re-serializing full message history + base64 images on every turn; record compact request metadata/references) and switch `ChatStore` polling from full-file `read_to_end` every 200–300ms to incremental byte-offset tail reads (`crates/shell/src/agent_chat/chat_store.rs:168-203`, `durable_chat.rs:242-246`).
- Debounce Limits slider writes in `durable_chat.rs:776-789` (commit on `drag_stopped() || lost_focus()`, not on every pixel `changed()`).
- Reduce redundant `Store::snapshot()` calls in `crates/mods/src/store.rs:144-207` and `crates/shell/src/provider_session.rs:253-293` (6× per foreign invocation -> 1 snapshot passed through) and avoid re-hashing unchanged dependency inventories 4× on `mod add`.
- Add headless multi-frame egui regression tests against `durable_chat::render` and notebook/composer views proving steady-state idle frames perform zero synchronous disk reads.

**Validation:**
```pwsh
cargo clippy -p cloud_terrastodon_ui_egui -p cloud_terrastodon_shell -p cloud_terrastodon_mods --all-targets -- -D warnings
cargo test --lib -p cloud_terrastodon_ui_egui -p cloud_terrastodon_shell -p cloud_terrastodon_mods
```

**Completion criteria:** No `egui::Ui` render path opens files, acquires OS locks, or replays NDJSON logs synchronously; idle frames do not spawn 3-second polling threads; Limits slider dragging writes once on commit; headless multi-frame tests pass.

---

### [x] 1.4 Fix P0 security, authorization, chat state-machine bugs, and port deleted behavioral tests

**Completion notes — Phase 1.4a (`f8f3884f`) & Phase 1.4b (2026-12-15):**
- **Phase 1.4a (`f8f3884f`, Astra + Orchestrator audit):**
  - Fixed `as --max-tokens <N>` ceiling regression (`chat_driver.rs`, `chat_usage.rs`) so approved overrides raise the default share limit up to context headroom.
  - Enforced caller-chat read scoping (`agent_approval_policy.rs`, `agent_chat_cli.rs`, `command_profile.rs`), blocked agent access to unsent drafts, redacted withheld rejection/denial reasons in `ChatEvent::visible_to(Agent)`, and consolidated duplicate `agent thread rename` onto `agent chat rename`.
  - Fixed stacked-policy 1-use permit burn (`cloud_terrastodon_executor.rs`, `operation_authorization_decision_log.rs`) by deferring permit charging until all stacked policies admit.
  - Added exclusive OS file locking, incremental tail reload, torn-tail recovery, and `sync_data()` to `decision-log.ndjson`.
  - Bound deferred context commits to active executing calls, audited steering supersession (`context_commit_superseded`), fixed executor cancellation classification, rejected empty final assistant replies, and closed interrupted/failed tool turns cleanly (schema v5, backward-compatible with v2–4).
  - Hardened Vox window rendezvous: owner-only Windows DACL (`protect_marker`) + `0o600` on Unix, stale dead-PID `.window` cleanup, frame-loop `Ping`, agent navigation tab-hijack rejection, and remote `CellApprove` rejection.
- **Phase 1.4b (Pi + Orchestrator audit):**
  - Ported 21 unported behavioral tests from `45e6c457^:crates/ui_egui/src/agent_chat/agent_chat_tool_handler_tests.rs` into `crates/shell/src/agent_chat/chat_runtime_review_tests.rs` (16 tests) and `chat_runtime_shell_tests.rs` (5 tests); remaining scenarios were already covered in `chat_runtime_tests.rs` / `durable_page_tests.rs`.
  - Porting uncovered and fixed two additional regressions in `crates/shell/src/agent_chat/chat_driver.rs`: stripping ANSI escape codes from `P::Rejected` diagnostics sent to the model, and restoring context-aware headroom guidance (`as text` / `as --max-tokens <suggested>` vs. narrowing instructions) in oversized output notices.
- Validation passed: `cargo clippy --offline --locked -p cloud_terrastodon_shell --no-deps --all-targets -- -D warnings` (0 warnings) and `cargo test --offline --locked --lib -p cloud_terrastodon_shell` (196/196 passed in 2.43s).

**Delegation:** Split cleanly — Astra (`codex exec`) for authorization/store/driver/Vox fixes; Pi (`--safe-delegate`) for porting the 27 deleted behavioral assertions from `45e6c457^:crates/shell/src/agent_chat_tool_handler_tests.rs` onto `chat_runtime_tests.rs`. Orchestrator reviews all diffs.

**Work:**
- **Fix `as --max-tokens <N>` ceiling regression (`crates/shell/src/agent_chat/chat_driver.rs:431-433`):** when `c.max_share_tokens` is `Some(requested)`, compute `usage.headroom_tokens.min(requested)` so an explicitly approved higher limit raises the default 4,096-token cap instead of clamping down to it.
- **Port the 27 deleted behavioral tests** from `45e6c457^:crates/shell/src/agent_chat_tool_handler_tests.rs` onto `crates/shell/src/agent_chat/chat_runtime_tests.rs` (including `as --max-tokens` override + headroom clamp, invalid projection field hints before approval, permit reuse/exhaustion/revocation, deferred promotion, and `as text`).
- **Scope agent chat reads & redact withheld text:**
  - Enforce `chat_id == caller_thread_id` for `ExecutionOrigin::Agent` across all `agent chat` read subcommands; require explicit grant (not auto-allowed via `[Read]` profiles) for `agent chat list` and `agent chat draft list` (`command_profile.rs`, `agent_approval_policy.rs`, `agent_chat_cli.rs`).
  - Redact `ChatProgress::Rejected(reason)` and `ChatProgress::Review { choice: Deny { reason, .. } }` in `ChatEvent::visible_to(Agent)` (`chat_event.rs:32-52`) unless disclosure resolved to `Allowed`.
- **Fix stacked-policy 1-use permit burn (`crates/execution/src/cloud_terrastodon_executor.rs:524-579, 706-768`):** separate read-only policy evaluation from `PermitUsed` charging so a permit is only consumed after every stacked policy admits the invocation.
- **Lock `decision-log.ndjson` (`crates/execution/src/operation_authorization_decision_log.rs:67-107, 741-791`):** mirror `ChatStore`'s exclusive OS file lock + tail reload + torn-tail recovery + `sync_data()` so concurrent CLI and GUI appends never corrupt or brick `open_shared()`.
- **Fix chat driver state-machine bugs:**
  - Deferred context commit steer race (`chat_transitions.rs:480-484`, `chat_snapshot.rs:243-260`): bind deferred commits to the active `tool_call_id` and emit an explicit `ContextCommitSuperseded` / `DeferredCommitAborted` event when steering supersedes a pending rewrite.
  - Executor cancellation classification (`chat_driver.rs:279-301, 370-402`): detect `executor.cancellation().is_cancelled()` / `CancellationError` and persist `Interrupted`/`Cancelled` instead of `Failed` (and never enter `AwaitingDisclosure` on cancellation).
  - Port `ensure_non_empty_final_reply` and tool-terminated interruption closure (preventing invalid `[Tool, User]` message sequences) from `ollama_conversation.rs` / `ollama_pending_turn.rs` into `ChatStore::drive` / `chat_transitions.rs`.
- **Harden Vox window control rendezvous (`crates/shell/src/agent_window.rs`, `crates/shell/src/agent_window_cli.rs`, `crates/ui_egui/src/notebook_host.rs`, `crates/ctmp_vox/src/window_service.rs`):**
  - Apply current-user-only Windows DACL on `.window` rendezvous files and unlink stale dead-PID files during discovery instead of burning the timeout on sequential 2s probes.
  - Route `Ping` through the egui frame loop (not a disconnected Tokio task) so hung UI detection is truthful.
  - Default agent navigation to new tabs (rejecting agent `--current` hijack and `notebook/*` unauthorized navigation) and gate `CellApprove` so arbitrary local callers cannot mint `ExecutionOrigin::User` approvals silently.

**Validation:**
```pwsh
cargo clippy -p cloud_terrastodon_execution -p cloud_terrastodon_shell -p cloud_terrastodon_ctmp_vox -p cloud_terrastodon_ui_egui --all-targets -- -D warnings
cargo test --lib -p cloud_terrastodon_execution -p cloud_terrastodon_shell -p cloud_terrastodon_ctmp_vox
```

**Completion criteria:** Every P0 defect above has a focused failing-before/passing-after unit or integration test, all 27 ported behavioral assertions pass on `ChatStore`, concurrent CLI+GUI decision-log appends succeed under test, and Clippy passes with `-D warnings`.

---

### [x] 1.5 Fix high-friction daily-driver UX truth bugs and layout jitter

**Completion notes (2026-12-15):**
- Implemented via Astra (`codex exec`) across 22 files in `crates/ui_egui/src/` (`+887/-177`) and diff-audited (zero production `.unwrap()`, zero sync disk I/O):
  - Truthful tool-sharing labels & tooltips (`Withheld`, `Withheld for size (notice only)`, `Shortened for model`, `Sent to model`).
  - Persistent dismissible/recovery-clearing errors across all 5 previously 1-frame-vanishing sites (`transcript_copy.rs`, `durable_chat.rs`, `portal_browser_toolbar.rs`, `agent_chat_tool_result.rs`, `notebook_cell.rs`).
  - Per-tab owned `ChatDraftLock` released immediately on leaving Drafts, closing tab, discarding, or saving; late background results cannot recreate closed editors.
  - `Copy with command` copies full paginated output; `Step`/`Run` disabled while paused; `Steer` requires an active run; `Save draft` and blocked Enter surface feedback; `Conversation` navigation clears stuck revision/JSON selections; `NavigationChanged` tracks full `PortalTabTarget` identity.
  - `OperationPage` state is per-tab with catalogue-loading feedback and working cancellation.
  - Replaced targeted `{:?}`/`{:#?}` debug dumps and raw nanosecond timestamps with human-readable formatting, stabilized live elapsed timer widths, and reserved activity-dock height to prevent composer bounce.
- Validation passed: `cargo clippy --offline --locked -p cloud_terrastodon_ui_egui --no-deps --all-targets -- -D warnings` (0 warnings) and `cargo test --offline --locked --lib -p cloud_terrastodon_ui_egui` (309/309 passed, including 5 new multi-frame headless tests).

**Delegation:** Astra (`codex exec`) or Pi (`--safe-delegate`), verified by Orchestrator via headless egui tests + visual smoke check.

**Work:**
- **Truthful tool-sharing labels (`crates/ui_egui/src/agent_chat/agent_chat_transcript.rs:446-455`):** distinguish `Withheld`, `Withheld for size (notice only)`, and `Sent to model` instead of showing `"· Truncated for model"` for every mismatch.
- **Persist errors in all 5 one-frame-vanishing call sites:** `transcript_copy.rs:99-110`, `durable_chat.rs:624-628`, `portal_browser_toolbar.rs:125-131`, `agent_chat_tool_result.rs:374`, and `notebook_cell.rs:790`.
- **Release `ChatDraftLock` cleanly (`durable_chat.rs:596-644`):** tie lock ownership to explicit active edit state that drops immediately on view/tab switch or close.
- **Fix chat controls & navigation state:**
  - Fix `Copy with command` silently copying only the current 32 KiB page (`agent_chat_tool_result.rs:378-384`).
  - Disable `Step` and `Run` while `status.paused` is true and disable `Steer` when idle; show feedback/count badge on `Save draft`.
  - Reset stuck `("revision", id)` / `json-tab` read-only state when clicking `Conversation` or navigating via Vox.
  - Add `Created` timestamp column to Chats inventory (`durable_chat.rs:113-187`) and restore system prompt as first visible message in conversation.
  - Replace global `MyApp::operation_page` (`app.rs:88`, `operation_page.rs:195-200`) with per-tab state so split panes work independently, suppress false `"provider version is inactive"` flashes while loading, and add a Cancel action.
  - Replace raw `{:?}`/`{:#?}` Debug dumps and nanosecond UTC timestamps in user-facing panels with human-readable formatting (`durable_chat.rs`, `durable_review.rs`, `mod_details.rs`, `notebook_cell_approval.rs`, `agent_chat_composer.rs`).
  - Fix horizontal jitter on live timers (tabular/monospace fixed-width slot) and eliminate the 36px composer bounce when the bottom activity bar appears/disappears (`portal_toasts.rs`, `notebook_cell.rs`, `mod_progress.rs`).
  - Update `NavigationChanged` (`window_event_log.rs:20-38`) to key on full `PortalTabTarget` instead of bare title string.
- **Upgrade UI tests:** add headless `durable_chat::render` tests (covering multi-frame error persistence, truthful labels, paused controls, and lock release) instead of relying solely on dead `#[cfg(test)] show_entry`.

**Validation:**
```pwsh
./check-all.ps1
cargo test --lib -p cloud_terrastodon_ui_egui
```

**Completion criteria:** All 5 error paths persist across multiple frames in headless tests, `ChatDraftLock` releases on tab switch, split `OperationPage` panes stay independent, truthful sharing badges render accurately, and `./check-all.ps1` passes.

---

## 6. Track 2 — Locked Specs & 7-Slice Safe Execution Order

All four Track 2 design specs were grilled with the user and audited in a 3-way read-only preflight conference (**GPT 6.3 Astra** via Codex, **SubQ Savant 1.4** via Pi, and **Claude Haiku 5.5** via Pi) on 2026-12-16, resolving all P0 security, capability, crate-cycle, and migration findings before writing code:

### [x] 2.1 Spec: Authorization Engine v2
- **Locked spec:** [authorization-engine-v2-spec.md](authorization-engine-v2-spec.md)
- **Key locks:** Zero hardcoded human-only CLI paths (`review respond`, `disclose`, `auth preflight`, delegation CLIs for humans and authorized reviewer agents) backed by four structural runtime mechanics (conjunctive deny-dominant admission, authenticated `CallerPrincipal` + anti-self-approval + monotonic delegation, handle/revocation physics with owning leases vs. non-owning receipts, fail-closed active baseline rules on upgrade); practical payload withholding with predicate-oracle guard (`where`/`find` taints `count`); redacted `decision-log.ndjson` digests for `Hidden` inputs; narrow read-only `teamy-figue` provenance API; unified typed `ReviewResponseDraft` across both Agent Chat and Notebook cells; fixes for `notebook run-all`, `OperationPage`, `durable_review.rs` idempotent persistence, and `notebook_cell.rs:752` render-thread I/O.

### [x] 2.2 Spec: Composable Shell I/O, Scoping, `tutor`, and Prompt Architecture
- **Locked spec:** [composable-shell-io-spec.md](composable-shell-io-spec.md)
- **Key locks:** Top-level `repo show|set|list` strictly separated from infallible `get-path <AppDir>`; absolute-path-only `open` with Windows `\\?\`/case/junction normalization, post-open file-identity check, privileged policy-dir protection, and zero default agent auto-permits; `path join` + lexical `scope push`/`scope pop` with RAII unwinding + static prepare-time analysis + close-on-drop owning leases; lazy UTF-8 `FileTextIndex` for `read` and polymorphic `substring`; `tutor <Topic>` + error-driven recovery hints; `AgentPromptStore` migration to versioned `SystemPromptSelection` (independent built-in vs. user dates + split-view UI) and CLI-controllable context usage / meter (`num_ctx`-aware).

### [x] 2.3 Spec: Reflected UI Control, Expression-Driven Left Nav & Omnibar
- **Locked spec:** [reflected-ui-omnibar-spec.md](reflected-ui-omnibar-spec.md)
- **Key locks:** HTTP GET Omnibar (multi-line Studio editor for read-only pipelines; zero provider calls on restore) vs. HTTP POST embedded `ActionCell` / parameterized preflight notebook widgets; Chrome-vs-Content bounded Ratatui-style `UiNode::Split` (all UI/semantics types in `cloud_terrastodon_shell`, zero crate cycles); non-colliding `PortalTabUiState` + strictly writable `PortalTabUiPatch` under `window tab *`; local-cache-only startup `NavEntrySpec`/`NavEntrySnapshot`; 3-tier CTMP guest UI + host-owned fail-closed `PaneSemanticsSnapshot` (dual AccessKit/UIA + opaque agent projection).

### [x] 2.4 Spec: Voice, Companion Mod Daemons, Generic CTMP v3 & Streaming
- **Locked spec:** [voice-companion-ctmp-spec.md](voice-companion-ctmp-spec.md)
- **Key locks:** Always one CT-owned managed daemon per mod (`ProviderDaemonPool` keyed by `(mod_key, activation_generation)`, never per-chat, with per-call `CallerPrincipal` auth & `LiveHandle` ownership); pure generic schema-driven `CtmpCall` Vox RPC (`PROTOCOL = 3`, `TypeGraph` validation, non-overlapping `CtmpControlMessage`); `PlaybackSession` + supervised async shutdown `LivePlaybackHandle` with honest `Exact | Bounded | Unknown` progress; `Teamy Transcriber` `UtteranceTimeline` (`Exact` vs. `Bounded`, `--after`/`--since`/`--include-uncertain`, recording/document/window commands); stage-ordered `new`/`snapshot`, bounded incremental streaming `map`, `pause` vs. `cancel`, resilient per-utterance `ollama run`, and notebook detach/stop/background fixes.

### Track 2 Master Execution Sequence (7 Slices — Adopted from Preflight Conference)

| Order | Slice | Primary Crates / Repos | Status | Exit Criterion |
| --- | --- | --- | --- | --- |
| 0 | **Harness prep** | `teamy-pi-extensions` | `[x]` | Committed `6492f16` in `teamy-pi-extensions`: allowed `relax`/`relax.exe` (`check`, `test`, `--version`, `--help`) + startup-frozen `PI_SAFE_RELAX_BIN` in `teamy-command-guard.ts` (11/11 guard tests + `pi --help` passed). |
| 1 | **Figue provenance & security baseline** | `../figue`, `execution`, `app` | `[x]` | Committed `1c9291a` in `../figue` (`ConfigFile`, `Provenance`, `DriverOutput::merged_config()`, `field_provenance()`) and Slice 1b in CT (20 execution domain types, `CliOutput` monotonic provenance + non-owning `clone_receipt`, `figue_provenance_bridge`, SHA-256 `Hidden` audit redaction; verified on both Makepad `relax` and Cargo: Clippy 0 warnings, 83/83 lib tests). |
| 2 | **Principal propagation & conjunctive admission** | `execution`, `shell`, `ui_egui` | `[x]` | Authenticated `CloudTerrastodonExecutor::caller()` end-to-end (`NotebookHostRequest` + `NotebookRunAll` preserving initiating principal, legacy caller-less launches fail closed as `AnonymousAgent`, synthetic `OperationPage` permits removed); conjunctive deny-dominant admission (revoked hard-deny + every referenced resource authorized); anti-self-approval (including anonymous + same-chat notebook cells) & monotonic delegation; fail-closed active mandatory baseline rules; immutable `created_by` / `last_edited_by` on `ChatDraft`/`ChatContextDraft` + secondary file-read authorization before disk probes. Verified on both Makepad `relax` (`ui_egui` check 0 errors; 43 `execution` + 198 `shell` lib tests) and Cargo (`clippy -D warnings` 0 warnings; 552/552 lib tests). |
| 3 | **Typed provenance & suspension survival** | `app`, `shell`, `ui_egui` | `[x]` | Figue provenance & `PipelineInputAuthorization` wired end-to-end; monotonic `ValueProvenance` + `where`/`count` predicate-oracle guard (`shape` & unfiltered `count` visible; filtered `where \| count` stays `Hidden` + `predicate_tainted`); `ChatBinding` suspension preserves provenance & expires live handles across restarts; `ShellStream` monotonic batch provenance; `hide`, `disclose`, `auth preflight`, and zero-disk-I/O bound `[[tool-result:#N]]` embeds. Verified on Makepad `relax` (`ui_egui` check 0 errors; 42 `app` + 201 `shell` lib tests) and Cargo (`clippy -D warnings` 0 warnings; 598/598 lib tests). |
| 4 | **Capability runtime & lexical frames** | `execution`, `app`, `shell` | `[x]` | Consolidated onto executor-owned `LiveHandleRegistry` (removing temporary `pipeline_authorization::HANDLES`); added `AttenuatedLiveHandle`, generation-bound lease/rights enforcement, `ShellStreamHandle` `LiveHandle` revocation, `ShellVariables` lexical frame stack (`ShellVariableFrame`, `scope push`/`scope pop`), RAII `ShellScopeGuard` error/cancel unwinding, static `ShellScopeAnalyzer`, and `var unset`/`if` fixes. Verified on Makepad `relax` (`ui_egui` check 0 errors; 43 `execution` + 206 `shell` lib tests) and Cargo (`clippy -D warnings` 0 warnings; 603/603 lib tests). |
| 5 | **Policy migration & unified Review UI** | `execution`, `shell`, `ui_egui` | `[x]` | Upgraded `ShellRuleExpression` (`$request.arguments` alias, typed null/missing presence, dynamic `$request.*` comparisons, `RulePhase` + `declassify`, first-class `review respond` CLI); added mandatory `built-in:chat-scope` rule with differential parity matrix (`legacy_chat_matrix`) retiring legacy `CommandProfile::permits_chat_access`; unified typed `ReviewResponseDraftEditor` across Agent Chat AND Notebook cells (Permit ↔ Deny field preservation, validation table, 1-click `Allow once`, deterministic idempotent `review_tx_id`, background `notebook_cell` authorization off render thread). Verified on Makepad `relax` (`ui_egui` check 0 errors; 44 `execution` + 211 `shell` lib tests) and Cargo (`clippy -D warnings` 0 warnings; 610/610 lib tests). |
| 6 | **Filesystem I/O, `tutor`/prompts & generic CTMP v3** | `shell`, `ctmp`, `ctmp_vox`, `ui_egui` | `[x]` | **6a (`4520d8a8`)**: Top-level `repo show\|set\|list`, `path join`, capability-backed `open`/`read`/`write`/indexed Unicode `substring` (Windows `\\?\`/junction/hard-link/TOCTOU/policy-dir guards + `FileTextIndex` + deterministic close-on-drop), retired `agent repo`, `tutor <Topic>` + error hints, versioned `SystemPromptSelection` migration + off-UI-thread split-view prompt UI, and `agent chat context usage`/`auto-meter` (Relax + Cargo 616/616 lib tests). **6b**: `ctmp::PROTOCOL = 3`, generic `CtmpCallRequest`/`CtmpControlMessage`/`CtmpStreamEvent`/`CtmpItemError`, fail-closed `TypeGraph` wire validator, generic `CtmpService`/`CtmpClient` retiring `AudioService`/`AudioEvent`, single-daemon-per-mod `ProviderDaemonPool` with revoke-during-start + reactivation safety, `stream pause`/`resume`, and updated `docs/ctmp.md` (verified on Relax `ui_egui` 0 errors, `ctmp` 2, `ctmp_vox` 1, `shell` 218 + Cargo 8-crate Clippy 0 warnings, 221 lib tests, `mod_admission::exact_management_grants` + live packaged `authorized_vox`). |
| 7 | **Reflected UI & conversational voice** | `shell`, `ui_egui`, `ctmp_vox` | `[x]` | **7a (`79609de7`)**: Bounded `UiNode::Split` (depth <= 16, nodes <= 512) + `ActionCell`, generalized read-only Omnibar + Studio editor (rejecting writes/stateful streams), `PortalTabUiState`/`PortalTabUiPatch` (`agent window tab *` over `WindowAction`), local-cache-only `NavSnapshotWorker` (removed `self.mods.inventory(ui)` from `portal_navigation.rs`), fail-closed `PaneSemanticsSnapshot` (AccessKit + opaque agent view + stale-generation rejection), and Track 1 UI polish (chat search/sort/archive, revision folding, fresh-profile `Enable built-ins`; Relax + Cargo 541/541 lib tests including 9/9 AccessKit tests). **7b**: Bounded `StreamHistory`, stage-ordered `new`/`snapshot`, bounded incremental streaming `map` (`bounded_stream_map.rs`) with backpressure and linked child `CancellationScope` draining, `CancelCommand` output cleanup, `PlaybackSession` + supervised non-blocking `Drop` `LivePlaybackHandle` (`Exact`/`Bounded`/`Unknown` progress, `Failed` on crash, inherited `DisclosurePolicy`), `UtteranceTimeline` (`--after`/`--since`/`--include-uncertain` + markdown chime bounds), resilient per-utterance `ollama run` (`OllamaTurnError`), notebook `"Detach from cell"` + `Reattach`, aligned `NotebookRunAll::stop` on background cells, one-shot `ct shell` `background` rejection, and removed hardcoded `ornith-1.5:9b` from `live-voice.notebook.json` (verified on Relax `check cloud_terrastodon` 0 errors, `execution` 45/45, `shell` 230/230 + Cargo 52-crate Serde check 0 deps, 9-crate Clippy 0 warnings, `execution` 45/45, `ollama_cli` 5/5, `shell` 230/230, `ui_egui` 316/316, `entrypoint` 101/102 [1 pre-existing fake-generator check from `dd5c7e00`]). |

---

## 7. Overall completion criteria (Track 1 Exit Gate — Complete 2026-12-15)

- [x] `./check-all.ps1` Serde check (`52/52` packages clean) and strict Clippy (`-D warnings`) pass across all touched Track 1 crates (`registry`, `execution`, `ctmp`, `ctmp_vox`, `mods`, `shell`, `ui_egui`; pre-existing `examples/group-management` compile error and external `teamy-vox` manifest warnings tracked separately).
- [x] Local `teamy-figue` override works offline/locked (`ct get-path --help` enumerates all `AppDir` variants) while holding off crates.io publication until Track 2 confirms no further Figue tweaks are needed.
- [x] Zero synchronous disk I/O occurs during steady-state egui rendering, verified by code audit and headless multi-frame tests (`7dc8a62a`, `5ece2d27`).
- [x] All Track 1 P0 defects (`f8f3884f`), 21 ported behavioral tests (`ba6d615e`), and Phase 1.5 UX truth/layout fixes (`5ece2d27`) pass offline with synthetic fixtures (`553/553` lib tests).
- [x] Every Track 1 slice is committed in coherent, Orchestrator-reviewed commits on `feature/ctmp` (`d4212069..5ece2d27`) with completion notes recorded under each work item above.

**Checkpoint (2026-12-16):** Track 1 is cleanly parked at `feature/ctmp` (`5ece2d27`) and sibling `figue` `feat/teamy/positional-enum-help` (`1ef8e7d`).

**Checkpoint (2026-12-17 — Track 2 Complete):** All Track 2 slices (0 through 7b) are implemented, Maestro-audited, dual-verified across Makepad `relax` and Cargo (`52/52` workspace crates zero direct Serde dependencies, strict `-D warnings` Clippy clean across all touched crates, all unit/headless-GUI/CTMP v3 tests green), and committed cleanly locally (`teamy-pi-extensions` `main` @ `6492f16`, `../figue` `feat/teamy/positional-enum-help` @ `1c9291a`, `Cloud-Terrastodon` `feature/ctmp` through Slice 7b). Local `teamy-figue` path override remains unpublished pending final user review; pre-existing unrelated `examples/group-management` compile error, external `teamy-vox` manifest warnings, and `dd5c7e00` `entrypoint` fake-response-generator audit entries remain tracked separately.
