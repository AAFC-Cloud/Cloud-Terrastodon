# Track 2 Setup, Smoke-Test, and Review Guide (`feature/ctmp`)

Start with the [branch handoff](ctmp-review-handoff.md) for the current
checkpoint, unresolved authorization findings and human review checklist.
This guide covers setup, earlier Track 2 commits and optional live checks.
For isolated review, use the [focused tests](#isolated-shell-authorization-checks)
and skip the general test suite and live walkthrough.

---

## 1. New Computer Setup

Check out `feature/ctmp` and run the following from the repository root. Cargo fetches the pinned Facet, Facet Format, Figue, and Vox revisions from GitHub. You can keep the checkout anywhere without cloning sibling repositories or editing manifests.

```powershell
cargo fetch --locked
```

The [workspace manifest](../../Cargo.toml) also redirects the sibling dependencies declared by Figue and Facet Format. Keep those patches in sync with the crates.io patches when changing revisions. The [CTMP Vox manifest](../../crates/ctmp_vox/Cargo.toml) pins both Vox crates to the same commit.

### Fast build & test commands

To keep incremental builds fast and avoid unnecessary feature-unification rebuilds of `azure_types`, keep a consistent `-p` set:

```powershell
# Launch the GUI (isolated test profile optional)
$env:CLOUD_TERRASTODON_PROFILE = "$env:TEMP\ct-track2-review"
cargo run --bin ct

# Scoped Clippy + core test suites
cargo clippy -p cloud_terrastodon_ctmp -p cloud_terrastodon_ctmp_vox -p cloud_terrastodon_mods `
  -p cloud_terrastodon_execution -p cloud_terrastodon_app -p cloud_terrastodon_ollama_cli `
  -p cloud_terrastodon_shell -p cloud_terrastodon_ui_egui -p cloud_terrastodon_entrypoint `
  --no-deps --all-targets -- -D warnings

cargo test --lib -p cloud_terrastodon_execution -p cloud_terrastodon_app -p cloud_terrastodon_shell -p cloud_terrastodon_ui_egui
```

For optional `relax` checks, the tested [Makepad revision](https://github.com/TeamDman/makepad/commit/fbf5edacb) is `fbf5edacb` on `fix/relax-rust2024-ctfe-and-windows-fixes`. Build it with `cargo build --release -p makepad-relax` and follow the [Relax compatibility notes](../makepad-relax-compatibility.md) for the shell test settings.

---

## 2. How to Review Track 2

Track 2 was landed in nine coherent, spec-grounded commits on `feature/ctmp` (plus `1c9291a` in `figue`). Review them in dependency order alongside the four locked specs under `docs/plans/`:

1. **Figue Provenance (`figue` @ `1c9291a`):** `ConfigFile` / `Provenance` exports and read-only `DriverOutput::merged_config()` / `field_provenance()`.
2. **Authorization Engine v2 (`fe5b6c42` → `d691962d`) — spec: [authorization-engine-v2-spec.md](authorization-engine-v2-spec.md):**
   - `fe5b6c42` (Slice 1b): 20 execution domain types, monotonic `CliOutput` provenance, non-owning receipts, Figue provenance bridge, SHA-256 redaction for `Hidden` audit entries.
   - `b7aa7010` (Slice 2): Authenticated `CallerPrincipal` propagation, conjunctive deny-dominant admission, anti-self-approval + monotonic delegation, fail-closed mandatory baseline rules, pre-disk secondary file-read auth.
   - `efc3705d` (Slice 3): Figue provenance + `PipelineInputAuthorization`, `where`/`count` predicate-oracle guard, `ChatBinding` suspension survival + restart expiry, `hide`, `disclose`, `safety preflight`, bound `[[tool-result:#N]]` embeds.
   - `6962e2fe` (Slice 4): Executor-owned `LiveHandleRegistry`, `AttenuatedLiveHandle`, generation-bound lease enforcement, lexical `ShellVariables` frames (`scope push`/`pop`) with RAII unwinding and static analysis.
   - `d691962d` (Slice 5): Upgraded `ShellRuleExpression`, `declassify`, first-class `review respond` CLI, mandatory `built-in:chat-scope` rule with differential parity matrix, unified `ReviewResponseDraftEditor` across Agent Chat & Notebook cells, and off-render-thread notebook authorization.
3. **Composable File I/O, `tutor`, Prompts & Context Meter (`4520d8a8`, Slice 6a) — spec: [composable-shell-io-spec.md](composable-shell-io-spec.md):**
   - Top-level `repo show|set|list`, `path join`, capability-backed `open`/`read`/`write`/Unicode `substring` (Windows `\\?\`/junction/hard-link/TOCTOU/policy-dir confinement, `FileTextIndex`, verified close-on-drop), retired `agent repo`, `tutor <Topic>` + recovery hints, versioned `SystemPromptSelection` migration + split-view UI, and `agent chat context usage`/`auto-meter`.
4. **Generic CTMP v3 & Single-Daemon Pool (`7a6fab4a`, Slice 6b) — spec: [voice-companion-ctmp-spec.md](voice-companion-ctmp-spec.md):**
   - `ctmp::PROTOCOL = 3`, fail-closed `TypeGraph` wire validator, generic `CtmpService`/`CtmpClient` retiring `AudioService`/`AudioEvent`, single-daemon-per-mod `ProviderDaemonPool` (revoke-during-start + reactivation safety), `stream pause`/`resume`, updated [docs/ctmp.md](../ctmp.md).
5. **Reflected UI, Generalized Omnibar & Cached Nav (`79609de7`, Slice 7a) — spec: [reflected-ui-omnibar-spec.md](reflected-ui-omnibar-spec.md):**
   - Bounded `UiNode::Split` (depth ≤ 16, nodes ≤ 512) + `ActionCell`, generalized read-only Omnibar + Studio editor, `PortalTabUiState`/`PortalTabUiPatch` (`agent window tab *` over `WindowAction`), local-cache-only `NavSnapshotWorker`, fail-closed `PaneSemanticsSnapshot` (AccessKit + opaque agent view + stale-generation rejection), chat search/sort/archive, revision folding, and fresh-profile `Enable built-ins`.
6. **Streaming Ergonomics, Supervised Playback & Utterance Timeline (`1d84abc0`, Slice 7b) — spec: [voice-companion-ctmp-spec.md](voice-companion-ctmp-spec.md):**
   - Bounded `StreamHistory`, stage-ordered `new`/`snapshot`, bounded incremental streaming `map` (`bounded_stream_map.rs`) with linked child `CancellationScope` draining, `PlaybackSession` + non-blocking `Drop` `LivePlaybackHandle`, `UtteranceTimeline`, resilient per-utterance `ollama run`, notebook `"Detach from cell"` + `Reattach`, aligned `NotebookRunAll::stop`, one-shot `ct shell` `background` rejection, and `live-voice.notebook.json` placeholder model.

---

## Isolated shell authorization checks

Use the [numbered plan and evidence](shell-planning-and-authorization.md#refactor-sequence-and-evidence)
for the shell refactor. Its focused tests use temporary stores, synthetic
rows and local review channels. Skip the live smoke tests below for this
review. Cargo offline mode alone does not isolate an application from its
configured credentials or services.

```powershell
cargo test --offline --locked -p cloud_terrastodon_execution --test operation_authorization_tests
cargo test --offline --locked -p cloud_terrastodon_shell --lib -- shell_run_as::tests review_submission::tests require_review_is_explicit
cargo test --offline --locked -p cloud_terrastodon_ui_egui --lib -- notebook_authorization_policy review_response_draft_editor long_legacy_rule_actions
```

Check that denied reads open no cursor, previews spend no uses, a saved
denial applies to a later row and an unavailable reviewer leaves the
operation unexecuted. The inventory test has an allowed control and a
blocked case. Both keep model delivery separate from human inspection.
Consult the [upgrade and rollback notes](authorization-engine-v2-spec.md#4-schema-evolution-and-backward-compatibility)
before using a new writer on an existing profile.

## 3. End-to-End Vertical Slice Smoke Test

1. **Fresh profile & UI basics:**
   - Open **Mods** (or **Agent Chat**) on a fresh profile -> verify **`Enable built-ins`** activates shipped built-ins.
   - Open **Agent Chat → System Prompt** -> verify side-by-side **Built-in (`2026-12-16`)** vs. **User prompt** split view and lossless `system-prompt.txt` migration.
   - Open **Chats** -> verify search, sort, and reversible archive.
2. **Omnibar & reflected tab state:**
   - Press `Ctrl+Shift+P` (or type a bare read-only expression directly) and run `help list --short | find chat | limit 10`. Press Enter to open the result. Verify that `repo set ...`, `ollama run`, `tts speak`, `transcriber listen`, and `job watch ...` are rejected while finite read-only inventory streams like `ct az resource-group list | table ...` are accepted. Use `? <query>` (or `Ctrl+Shift+N` / `Ctrl+K`) to force a resource search.
   - Open two tabs at the same address and verify independent scroll/filter state; test `agent window tab list`, `agent window tab show <TAB_ID>`, and `agent window tab scroll <TAB_ID> --fraction 0.5`.
3. **Composable file I/O & `tutor`:**
   - Run `tutor --help`, `tutor files`, `open Cargo.toml` (hint check), `cat` (hint check).
   - Run:
     ```text
     repo set <path-to-Cloud-Terrastodon>
     scope push; $f = open $(path join $(repo show) "Cargo.toml"); $f | read --line 1 --count 25; scope pop
     ```
   - Verify writes targeting CT's config directory are denied.
4. **Authorization Engine v2, review UI & hidden provenance:**
   - Check `agent chat context usage <CHAT_ID>` and `agent chat context auto-meter <CHAT_ID> --enabled true --threshold-percent 75`.
   - Ask an agent to read a repo file -> verify `open` pauses in `AwaitingApproval` -> test Permit ↔ Deny field preservation, `One call` followed by `Submit`, and `review respond <CHAT_ID> <CALL_ID> --revision <REV> --decision permit`.
   - Verify `safety preflight`, `hide`, predicate-oracle guard (`$secret | where ... | count`), and bound `[[tool-result:#N]]` embeds.
5. **Streaming & notebook fixes:**
   - Detach a background notebook cell -> verify `Running in background` + `Reattach` preserves `live_output` and `runtime_approvals`.
   - Confirm one-shot `ct shell "echo hello | background"` fails fast with a clear persistent-session message.
6. **Live voice companions (follow-up outside this repo):**
   - Rebuild `Teamy Transcriber` and `Teamy TTS` against `ctmp::PROTOCOL = 3` (`CtmpService` / `CtmpClient`), re-package, and permit/activate the new digests before running `live-voice.notebook.json` end-to-end.

---

## 4. Follow-Up UX Fixes Completed After First Live Smoke Test

1. **Explicit cold-load indicators & `AppWorkTracker` visibility (Resolved):**
   - `background_load::load_with_activity` registers initial cold loads in `AppWorkTracker` with tracing spans, and `LoadState::Loading` renders non-shifting `"Loading ..."` placeholders across Chats, Conversation, History, Limits, Permissions, System Prompt, Notebooks, and Mods while `LoadState::Refreshing` keeps prior content visible without blanking.
2. **Omnibar expressions and resource searches:**
   - Bare read-only shell expressions (such as `help list --short` or `ct az resource-group list | count`) run directly from the Omnibar; `Ctrl+Shift+P` still starts an explicit `> ` command draft so command syntax errors are reported rather than falling back to search.
   - `Ctrl+Shift+N` or `Ctrl+K` starts a `? ` resource search. Use `? <query>` to force a resource search even when the text matches a command name (e.g., `? echo hello`). Infrastructure failures reading the mod store surface an error instead of falling back to search.
   - `Ctrl+L` selects the current text. Typing and pasting edit a draft. Enter submits it and Escape discards it without changing the current page or filter.
   - Studio accepts a multiline expression without any prefix. Press `Ctrl+Enter` to open it.
