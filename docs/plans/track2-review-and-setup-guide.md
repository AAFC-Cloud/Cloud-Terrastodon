# Track 2 Setup, Smoke-Test, and Review Guide (`feature/ctmp`)

This guide captures everything needed to check out, build, smoke-test, and review the Track 2 work on a fresh machine, plus the two UX follow-ups identified during initial testing.

---

## 1. New Computer Setup

`feature/ctmp` currently uses temporary local path dependencies while iterating on `teamy-figue` (before publishing to crates.io) and `teamy-vox`.

### 1.1 Clone / pull the required repositories

Place the sibling repositories under a common root (shown below as `<repos>`):

| Repo | Remote | Branch | Verified Commit |
| --- | --- | --- | --- |
| **Cloud Terrastodon** | `https://github.com/aafc-cloud/Cloud-Terrastodon` | `feature/ctmp` | `1d84abc0` (+ this guide) |
| **Teamy Figue** | `https://github.com/TeamDman/figue` | `feat/teamy/positional-enum-help` | `1c9291a` |
| **Teamy Facet** | `https://github.com/TeamDman/facet` | `teamy-main` | `f570b6e2e` |
| **Teamy Facet Format** | `https://github.com/TeamDman/facet-format` | `teamy-main` | `1f4ea72` |
| **Teamy Vox** | `https://github.com/TeamDman/vox` | `teamy-main` | `db3d7b4e` |
| **Makepad (`relax`, optional)** | `https://github.com/TeamDman/makepad` | `fix/relax-rust2024-ctfe-and-windows-fixes` | `fbf5edacb` |

Example PowerShell setup:

```powershell
$repos = "<path-to-your-repos-root>" # e.g. C:\Repos or G:\Programming\Repos
New-Item -ItemType Directory -Force -Path $repos | Out-Null

git clone -b feature/ctmp https://github.com/aafc-cloud/Cloud-Terrastodon.git "$repos\Cloud-Terrastodon"
git clone -b feat/teamy/positional-enum-help https://github.com/TeamDman/figue.git "$repos\figue"
git clone -b teamy-main https://github.com/TeamDman/facet.git "$repos\facet"
git clone -b teamy-main https://github.com/TeamDman/facet-format.git "$repos\facet-format"
git clone -b teamy-main https://github.com/TeamDman/vox.git "$repos\vox"
```

### 1.2 Adjust the two local path blocks for your machine

Update the drive/root prefix in these two manifests if your sibling checkouts are not under `G:/Programming/Repos`:

1. **`Cargo.toml` (`[patch.crates-io]` at the bottom of the file):** point `facet`, `facet-format`, and `figue` to your `<repos>` path.
2. **`crates/ctmp_vox/Cargo.toml` (`vox` and `vox-stream`):** point both paths to `<repos>/vox/rust/vox` and `<repos>/vox/rust/vox-stream`.

### 1.3 Fast build & test commands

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

If you also clone and build Makepad `relax` (`cargo build --release -p makepad-relax`), see [docs/makepad-relax-compatibility.md](../makepad-relax-compatibility.md) for fast inner-loop checks (`RUST_MIN_STACK=16777216`, `--test-threads=1` on `cloud_terrastodon_shell`).

---

## 2. How to Review Track 2

Track 2 was landed in nine coherent, spec-grounded commits on `feature/ctmp` (plus `1c9291a` in `figue`). Review them in dependency order alongside the four locked specs under `docs/plans/`:

1. **Figue Provenance (`figue` @ `1c9291a`):** `ConfigFile` / `Provenance` exports and read-only `DriverOutput::merged_config()` / `field_provenance()`.
2. **Authorization Engine v2 (`fe5b6c42` → `d691962d`) — spec: [authorization-engine-v2-spec.md](authorization-engine-v2-spec.md):**
   - `fe5b6c42` (Slice 1b): 20 execution domain types, monotonic `CliOutput` provenance, non-owning receipts, Figue provenance bridge, SHA-256 redaction for `Hidden` audit entries.
   - `b7aa7010` (Slice 2): Authenticated `CallerPrincipal` propagation, conjunctive deny-dominant admission, anti-self-approval + monotonic delegation, fail-closed mandatory baseline rules, pre-disk secondary file-read auth.
   - `efc3705d` (Slice 3): Figue provenance + `PipelineInputAuthorization`, `where`/`count` predicate-oracle guard, `ChatBinding` suspension survival + restart expiry, `hide`, `disclose`, `auth preflight`, bound `[[tool-result:#N]]` embeds.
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

## 3. End-to-End Vertical Slice Smoke Test

1. **Fresh profile & UI basics:**
   - Open **Mods** (or **Agent Chat**) on a fresh profile -> verify **`Enable built-ins`** activates shipped built-ins.
   - Open **Agent Chat → System Prompt** -> verify side-by-side **Built-in (`2026-12-16`)** vs. **User prompt** split view and lossless `system-prompt.txt` migration.
   - Open **Chats** -> verify search, sort, and reversible archive.
2. **Omnibar & reflected tab state:**
   - Run a read-only pipeline (`help list --short | find chat | limit 10`); confirm mutating/streaming commands (`repo set ...`, `ollama run`, `tts speak`, `transcriber listen`) are rejected in the Omnibar.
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
   - Ask an agent to read a repo file -> verify `open` pauses in `AwaitingApproval` -> test Permit ↔ Deny field preservation, `Allow once`, and `review respond <CHAT_ID> <CALL_ID> --revision <REV> --decision permit`.
   - Verify `auth preflight`, `hide`, predicate-oracle guard (`$secret | where ... | count`), and bound `[[tool-result:#N]]` embeds.
5. **Streaming & notebook fixes:**
   - Detach a background notebook cell -> verify `Running in background` + `Reattach` preserves `live_output` and `runtime_approvals`.
   - Confirm one-shot `ct shell "echo hello | background"` fails fast with a clear persistent-session message.
6. **Live voice companions (follow-up outside this repo):**
   - Rebuild `Teamy Transcriber` and `Teamy TTS` against `ctmp::PROTOCOL = 3` (`CtmpService` / `CtmpClient`), re-package, and permit/activate the new digests before running `live-voice.notebook.json` end-to-end.

---

## 4. Follow-Up UX Fixes Identified During First Live Smoke Test (Next Session)

1. **Agent Chat light-gray loading state without bottom-right toast / work logs:**
   - **Root cause:** `crates/ui_egui/src/background_load.rs::load` (used by `durable_chat::load_inventory` and snapshot reads) runs `tokio::task::spawn_blocking` directly without registering the task in `AppWorkTracker`. While loading on first open, the page renders a dim/light-gray empty state with no bottom-right activity toast or entry in the Background Work / logs panel.
   - **Next fix:** Surface an explicit loading indicator and wire long-running background loads (or `background_load` slots exceeding a short threshold) into `AppWorkTracker` + structured tracing spans so the activity dock and logs always identify what is running.
2. **Omnibar single-stage expression routing & Studio `Ctrl+Enter`:**
   - **Root cause:** `crates/ui_egui/src/portal_browser_toolbar.rs:145-148` only parses Omnibar input as a shell `OperationAddress` when `submit` (Studio button), `search.contains('|')`, or `search.trim_start().starts_with("ct ")` — otherwise it falls through to searching all Azure resources. Studio's multiline `TextEdit` also only submits via the `Open expression` button rather than `Ctrl+Enter`.
   - **Next fix:** Detect valid read-only shell commands/expressions directly in the Omnibar (so `help list --short` runs as an expression without requiring `ct `, `|`, or opening Studio) while keeping plain free-text resource search clean, and add `Ctrl+Enter` shortcut submission inside the Studio multiline editor.
