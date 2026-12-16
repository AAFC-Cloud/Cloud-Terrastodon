# Voice, Companion Mod Daemons, Generic CTMP Vox Dispatch, and Streaming Ergonomics Specification (Phase 2.4)

**Status:** Approved design spec (grill complete 2026-12-16; ready for implementation)  
**Working branch:** `feature/ctmp`  
**Parent roadmap:** [feature-ctmp-stabilization-and-redesign.md](feature-ctmp-stabilization-and-redesign.md)  
**Depends on:** [authorization-engine-v2-spec.md](authorization-engine-v2-spec.md) (Phase 2.1 Level 1 handles, `ShellRuleExpression` v2, and `ValueProvenance`) and [reflected-ui-omnibar-spec.md](reflected-ui-omnibar-spec.md) (Phase 2.3 mod-contributed UI pages)

---

## 1. Purpose and confirmed design decisions

Phase 2.4 generalizes Cloud Terrastodon's CTMP mod runtime from single-slot specialized audio/status RPCs into a multi-mod managed daemon pool with one generic schema-driven Vox protocol, first-class conversational voice lifecycles (`Teamy Transcriber` + `Teamy TTS`), and stage-ordered resilient streaming pipelines:

1. **Always CT-owned managed daemon per mod; windows are mod domain commands:**
   - Cloud Terrastodon always spawns and manages a verified headless daemon per active mod (`ProviderDaemonPool`, replacing today's single global `WARM: Mutex<Option<ProviderSession>>` slot).
   - Every CT mod supports headless daemon execution without requiring a window. When a mod also provides a windowed desktop experience (such as `Teamy Transcriber` or `Teamy TTS`), the mod exports its own typed CLI commands through its CTMP manifest for listing, opening, focusing, and controlling its windows—keeping CT's host daemon lifecycle uniform and deterministic.
2. **Pure generic schema-driven `CtmpCall` RPC over Vox (for all mod commands, including real-time playback control):**
   - Replace specialized `Audio` / `Status`-only Vox service traits (`crates/ctmp_vox/src/audio_service.rs`, `audio_event.rs`) with one generic schema-driven Vox RPC (`CtmpService` / `CtmpClient`):
     - `describe() -> String` (verified byte-for-byte against the pinned, SHA-256-locked `Manifest` and `TypeGraph`).
     - `invoke(request: CtmpCallRequest, events: Tx<CtmpStreamEvent>, control: Rx<CtmpControlMessage>) -> bool`.
   - Every ordinary command, streaming producer, Phase 2.3 mod UI snapshot, Transcriber query, and real-time TTS playback control message flows through this single validated Facet protocol.
3. **Explicit `PlaybackSession` state machine + Level 1 `LivePlaybackHandle`:**
   - Audio playback is modeled as a first-class state machine (`Queued -> Playing <-> Paused -> Completed | Interrupted | Failed`).
   - Interruption reports exact spoken progress (`Interrupted { char_offset, word_index, elapsed_ms, spoken_prefix, remaining_text }`) so an agent knows truthfully what the human heard before barge-in or cancel.
   - Live playback control (`Pause`, `Resume`, `SetVolume`, `SetGain`, `Interrupt`, `ClearQueue`) travels over the call's bidirectional `CtmpControlMessage` channel via a Level 1 `LivePlaybackHandle` in `ShellVariables` (governed by Phase 2.1 Authorization Engine v2 and interrupted cleanly on drop or revocation).
4. **Unified `UtteranceTimeline` contract for `Teamy Transcriber`:**
   - Mod commands expose recording state read/toggle (`recording show`, `recording start|stop|toggle`), open document listing & contents (`document list`, `document show`), window controls (`window list`, `window show|focus|hide`), and live streaming (`listen`).
   - Timestamp-sliced utterance queries (`utterances --after <timestamp> [--include-bounded]`) distinguish exact runtime timestamps from historical persisted markdown bounds without fabricating fake timestamps:
     - Live utterances recorded while running carry `UtteranceTime::Exact(jiff::Timestamp)`.
     - Persisted historical markdown utterances carry `UtteranceTime::Bounded { not_before: Option<Timestamp>, not_after: Option<Timestamp> }` derived from document-start headers and hourly chime markers.
5. **Resilient, stage-ordered streaming pipelines:**
   - Evaluate `new` and `snapshot` strictly at their actual pipeline stage position (fixing today's order-insensitive `commands.any(New)` / `commands.any(Snapshot)` flags in `stream_pipeline.rs`).
   - Bound concurrent streaming `map` execution using linked cooperative child scopes (`ConcurrentIteratorExt` / `map_concurrent_scoped`, draining admitted required work on error or cancellation).
   - Separate stream `pause` (suspend consumption while keeping cursor/producer state intact) from `cancel` (`CancelCommand` terminating the producer while preserving already-accepted items).
   - Emit per-utterance `Result<T, E>` values from `ollama run` inside streaming pipelines so a single model/tool failure never tears down a live conversational voice loop (`transcriber listen | ollama run ... | tts speak`).

---

## 2. Domain types and protocol contracts

All production types follow [AGENTS.md](../../AGENTS.md) (one type per file, Facet-only, `#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]` on wire structs, `jiff::Timestamp` for instants, `std::time::Duration` for elapsed durations, `register_thing!` on reflected contracts).

### 2.1 Managed multi-mod daemon pool (`ProviderDaemonPool` in `cloud_terrastodon_shell`)

```rust
#[derive(Debug, Clone, PartialEq, Eq, Hash, Facet)]
pub struct ProviderDaemonKey {
    pub mod_key: String,
    pub principal: CallerPrincipal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum ProviderDaemonState {
    Stopped,
    Starting,
    Ready,
    Draining,
    Revoked,
}
```
- Replaces the single global `static WARM: Mutex<Option<ProviderSession>>` with a concurrent pool keyed by `(mod_key, CallerPrincipal)` so `Teamy Transcriber`, `Teamy TTS`, and other mods run concurrently without evicting one another and without cross-principal process sharing.
- **Bundle integrity & revocation invariants (preserved and extended from `provider_session.rs`):**
  - Locks the executable and every manifest dependency with `FILE_SHARE_READ` on Windows and verifies SHA-256 digests before spawn.
  - Verifies `describe()` matches the pinned `Manifest` before dispatching any call.
  - Re-checks mod activation and active permit expiry before every dispatch; revoking a mod in `ModStore` transitions its pool entries immediately to `Revoked`, cancels in-flight calls, and terminates the managed child process.
  - Supports explicit idle timeout reclamation (`Draining -> Stopped`) while keeping daemons alive as long as active streaming calls or live handles hold a lease.

### 2.2 Generic schema-driven `CtmpCall` Vox RPC (`cloud_terrastodon_ctmp` + `cloud_terrastodon_ctmp_vox`)

```rust
#[derive(Debug, Clone, PartialEq, Eq, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct CtmpCallRequest {
    /// Canonical command path declared in the mod's manifest (e.g. `["tts", "speak"]`).
    pub command_path: Vec<String>,
    /// Canonical typed arguments validated against the manifest's `TypeGraph`.
    pub arguments_json: String,
    /// Optional typed pipeline input JSON validated against the command's declared input shape.
    #[facet(default)]
    pub pipeline_input_json: Option<String>,
    /// True when the caller expects a streaming event sequence rather than a single value.
    pub streaming: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum CtmpControlMessage {
    /// Gracefully cancel the in-flight invocation (producer emits terminal `Cancelled` or `StateUpdate` + `Cancelled`).
    Cancel {
        #[facet(default)]
        reason: Option<String>,
    },
    /// Pause producer/playback delivery without tearing down the session.
    Pause,
    /// Resume a paused producer/playback session.
    Resume,
    /// Schema-validated mid-flight control command (e.g. `set-volume`, `set-gain`, `interrupt`, `clear-queue`).
    Command {
        name: String,
        arguments_json: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum CtmpStreamEvent {
    /// One typed Facet JSON item (or per-item structured error) validated against the declared output shape.
    Item(Result<String, CtmpItemError>),
    /// Structured mid-flight state snapshot (e.g. `PlaybackStateSnapshot` or `PaneSemanticsSnapshot`).
    StateUpdate {
        type_name: String,
        payload_json: String,
    },
    /// Human-readable diagnostic line (never silently mixed into typed items).
    Diagnostic(String),
    /// Bounded progress telemetry.
    Progress { items: u64, bytes: u64 },
    /// Normal completion (optional final summary JSON, e.g. final `PlaybackOutcome`).
    Completed {
        #[facet(default)]
        summary_json: Option<String>,
    },
    /// Cancellation acknowledged by the provider (optional partial-progress payload, e.g. spoken offset).
    Cancelled {
        #[facet(default)]
        summary_json: Option<String>,
    },
    /// Terminal invocation failure.
    Failed(String),
}
```
- Both `CtmpCallRequest` inputs and `CtmpStreamEvent::Item` / `StateUpdate` payloads are validated against the mod's pinned `TypeGraph` at the host boundary (with size caps, e.g. 8 MiB per frame).
- Legacy `AudioEvent` / `AudioService` / `ProviderClient::status` are retired once migrated onto `CtmpService` / `CtmpClient` (no permanent compatibility shims).

### 2.3 Audio playback contract & `LivePlaybackHandle`

```rust
#[derive(Debug, Clone, PartialEq, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct PlaybackInterruption {
    /// UTF-8 character offset in the input utterance reached when playback stopped.
    pub char_offset: usize,
    /// 0-based word index reached when playback stopped (if known by the backend).
    #[facet(default)]
    pub word_index: Option<usize>,
    /// Elapsed wall playback duration before interruption.
    pub elapsed: std::time::Duration,
    /// Exact text slice already spoken to the user.
    pub spoken_prefix: String,
    /// Unspoken remainder of the utterance.
    pub remaining_text: String,
}

#[derive(Debug, Clone, PartialEq, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum PlaybackStatus {
    Queued { position: usize },
    Playing {
        char_offset: usize,
        elapsed: std::time::Duration,
        volume: f32,
        gain_db: f32,
    },
    Paused {
        char_offset: usize,
        elapsed: std::time::Duration,
        volume: f32,
        gain_db: f32,
    },
    Completed {
        total_elapsed: std::time::Duration,
    },
    Interrupted(PlaybackInterruption),
    Failed {
        reason: String,
    },
}
```
- **Level 1 `LivePlaybackHandle`:** Starting a playback operation returns a `CliOutput` carrying a `LivePlaybackHandle` registered in Phase 2.1's `LiveHandleRegistry` (rights: `Read` status, `Write` pause/resume/volume/gain, `Cancel` interrupt/clear-queue).
- Piping `$playback | tts pause`, `$playback | tts resume`, `$playback | tts volume 0.7`, or `$playback | tts interrupt` sends `CtmpControlMessage` over the active Vox call's control channel without opening a second RPC.
- Dropping `$playback` (via `var unset` / `scope pop`) or revoking it in `LiveHandleRegistry` sends `CtmpControlMessage::Cancel`, awaits the provider's terminal `Cancelled { summary_json }` with bounded drain timeout so `PlaybackInterruption` is captured cleanly for the agent/notebook, and releases the daemon lease.

### 2.4 `Teamy Transcriber` unified `UtteranceTimeline` contract

```rust
#[derive(Debug, Clone, PartialEq, Eq, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum UtteranceTime {
    /// Captured live in memory while the Transcriber daemon is running.
    Exact(jiff::Timestamp),
    /// Reconstructed from persisted markdown using document-start headers and hourly chime markers;
    /// preserves honest uncertainty instead of fabricating exact timestamps.
    Bounded {
        #[facet(default)]
        not_before: Option<jiff::Timestamp>,
        #[facet(default)]
        not_after: Option<jiff::Timestamp>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct TranscriberUtterance {
    pub utterance_id: String,
    pub document_id: String,
    pub text: String,
    #[facet(default)]
    pub ipa: Option<String>,
    pub time: UtteranceTime,
}
```
- **Query semantics (`transcriber utterances --after <ts> [--include-bounded]`):**
  - Default (`--include-bounded=false`): returns `Exact(t)` where `t >= after`, plus `Bounded { not_before: Some(lo), .. }` where `lo >= after` (guaranteed after `after`).
  - With `--include-bounded`: also includes `Bounded { not_after: Some(hi), .. }` where `hi >= after` (possibly after `after`, with `UtteranceTime::Bounded` visibly preserved so downstream callers/agents see the uncertainty).
- **Companion control commands (exported via Transcriber's CTMP manifest):**
  - `transcriber recording show | start | stop | toggle`
  - `transcriber document list | show <doc_id>`
  - `transcriber utterances --after <ts> [--document <doc_id>] [--include-bounded]`
  - `transcriber listen` (streaming `TranscriberUtterance` with `UtteranceTime::Exact`)
  - `transcriber window list | show | focus | hide` (mod-owned window controls exposed uniformly to CT)

### 2.5 Stage-ordered streaming pipelines & resilient voice loops (`cloud_terrastodon_shell`)

- **Stage-ordered `new` and `snapshot` (`StreamPipeline`):**
  - Replace global `future_only` / `snapshot` booleans in `stream_pipeline.rs:135-145` with explicit ordered cursor operators in the pipeline stage list:
    - `new` advances the cursor to the current live tail **at that stage** (discarding prior history before downstream filters/maps).
    - `snapshot` materializes all currently buffered items up to the current tail **at that stage** and closes the finite slice without stopping the upstream producer.
    - Thus `stream | where ... | snapshot`, `stream | new | where ...`, and `stream | snapshot | where ...` all execute strictly in written stage order.
- **Bounded linked-scope concurrent streaming `map`:**
  - Streaming `map` uses a bounded concurrency limit (defaulting to a safe cap, configurable via `--concurrency <N>` or `--no-parallel`) and executes each row inside a linked child `CancellationScope` (`cancellable_scope`), draining admitted required work on failure or cancellation.
- **Distinct `pause` vs. `cancel` stream controls:**
  - `stream pause <handle>` / `stream resume <handle>` sends `CtmpControlMessage::Pause` / `Resume` (or pauses local cursor polling) without terminating the stream.
  - `cancel` (`CancelCommand`) terminates the producer (`CtmpControlMessage::Cancel`), drains its terminal event, and preserves all already-accepted items in `StreamHistory`.
- **Per-utterance `Result` emission in `ollama run`:**
  - When `ollama run` consumes a stream (e.g. `transcriber listen | ollama run --chat <id> | map { tts speak $_ }`), each incoming utterance yields a typed `Result<OllamaTurnOutput, OllamaTurnError>` item onto the output stream instead of aborting the whole pipeline on a single transient model or tool failure. Downstream `try` / `where-variant Ok` / `map` stages handle successes and surface errors inline while the live voice loop stays alive.

---

## 3. Explicit state machines

### 3.1 Managed mod daemon lifecycle (`ProviderDaemonPool`)

```mermaid
stateDiagram-v2
    [*] --> Stopped
    Stopped --> Starting: First authorized CtmpCall for (mod_key, CallerPrincipal)
    Starting --> VerificationFailed: Bundle hash mismatch, protocol mismatch, or describe() != pinned Manifest
    VerificationFailed --> Stopped: Kill child & release file locks

    Starting --> Ready: Manifest verified & Vox connection established
    Ready --> Ready: Serve concurrent CtmpCalls (re-verify mod active + permit before each call)
    Ready --> Draining: Idle timeout elapsed with zero active calls & zero LiveHandles
    Draining --> Ready: New authorized CtmpCall arrives before shutdown completes
    Draining --> Stopped: Graceful daemon exit & lock release

    Ready --> Revoked: Mod revoked/disabled in ModStore OR hard process crash
    Draining --> Revoked: Mod revoked/disabled in ModStore
    Revoked --> Stopped: Cancel all in-flight CtmpCalls, mark LiveHandles revoked, terminate child
```

### 3.2 Audio `PlaybackSession` & barge-in interruption lifecycle

```mermaid
stateDiagram-v2
    [*] --> Queued: tts speak submitted over CtmpCall (LivePlaybackHandle minted)
    Queued --> Playing: Audio device / queue head begins speaking
    Queued --> Interrupted: CtmpControlMessage::Cancel / Interrupt / ClearQueue before start (char_offset = 0)

    Playing --> Paused: CtmpControlMessage::Pause (holds char_offset & elapsed)
    Paused --> Playing: CtmpControlMessage::Resume
    Playing --> Playing: CtmpControlMessage::Command(set-volume / set-gain)
    Paused --> Paused: CtmpControlMessage::Command(set-volume / set-gain)

    Playing --> Completed: Utterance finishes naturally -> CtmpStreamEvent::Completed
    Playing --> Interrupted: Barge-in / Cancel / handle drop / revoke -> CtmpStreamEvent::Cancelled(PlaybackInterruption)
    Paused --> Interrupted: Cancel / handle drop / revoke -> CtmpStreamEvent::Cancelled(PlaybackInterruption)

    Playing --> Failed: Audio backend error -> CtmpStreamEvent::Failed
    Queued --> Failed: Synthesis error -> CtmpStreamEvent::Failed

    Completed --> [*]
    Interrupted --> [*]
    Failed --> [*]
```

### 3.3 Live conversational voice loop (`transcriber listen | ollama run | tts speak`)

```mermaid
stateDiagram-v2
    [*] --> Listening: transcriber listen stream opened (UtteranceTime::Exact)
    Listening --> ProcessingUtterance: Utterance arrives -> ollama run linked child scope
    ProcessingUtterance --> SpeakingReply: Ok(reply) -> start PlaybackSession (LivePlaybackHandle)
    ProcessingUtterance --> Listening: Err(turn_error) -> emit Result::Err item & surface diagnostic (stream stays alive)

    SpeakingReply --> Listening: Playback Completed
    SpeakingReply --> BargeInInterrupt: New utterance arrives OR user clicks Interrupt/Pause
    BargeInInterrupt --> Listening: Send Cancel -> record PlaybackInterruption { spoken_prefix, remaining_text } into chat context -> process new utterance

    Listening --> Paused: stream pause -> CtmpControlMessage::Pause
    Paused --> Listening: stream resume -> CtmpControlMessage::Resume
    Listening --> Stopped: cancel / CancellationScope -> drain terminal events & preserve history
    Stopped --> [*]
```

---

## 4. Phased implementation slices (for execution after spec sign-off)

1. **Slice 2.4a — Generic schema-driven `CtmpCall` Vox RPC & `ProviderDaemonPool` (`cloud_terrastodon_ctmp`, `cloud_terrastodon_ctmp_vox`, `cloud_terrastodon_shell`):**
   - Implement `CtmpCallRequest`, `CtmpControlMessage`, `CtmpStreamEvent`, `TypeGraph` payload validation, and `ProviderDaemonPool` keyed by `(mod_key, CallerPrincipal)` with verified bundle locks and immediate revocation teardown.
   - Retire bespoke `AudioService` / `AudioEvent` / single-slot `WARM` once all callers migrate cleanly.
   - Track release-hygiene prerequisite: replace local `vox` / `vox-stream` path pins in `crates/ctmp_vox/Cargo.toml` before publishing `cloud_terrastodon_shell`.
2. **Slice 2.4b — Stage-ordered streaming pipelines, bounded linked-scope `map`, `pause`/`cancel`, notebook stream lifecycle fixes, and `ollama run` per-utterance `Result` (`cloud_terrastodon_shell`, `cloud_terrastodon_entrypoint`, `cloud_terrastodon_ui_egui`):**
   - Fix `StreamPipeline` so `new` and `snapshot` execute strictly in stage order.
   - Convert streaming `map` to bounded linked-scope concurrency with cooperative draining.
   - Add distinct `stream pause` / `stream resume` vs. `cancel`, fix `CancelCommand` planned `output_shape` (`String`, retiring `ask_by_default` via Phase 2.1 rules), and emit per-utterance `Result<T, E>` from streaming `ollama run`.
   - Fix notebook/shell stream bugs surfaced in the Track 1 audit: stop `"Detach from cell"` (`notebook_cell.rs:966-974`) from dropping `live_output` or `runtime_approvals`; align `NotebookRunAll::stop` and `NotebookRun::cancel` on `Background` cells; fix one-shot `ct shell` `terminal_stream::invoke` defeating the `background` session guard and mid-pipeline `background` dropping downstream stages; update `live-voice.notebook.json` to remove hardcoded `ornith-1.5:9b` and use stateful/resilient `ollama run`.
3. **Slice 2.4c — `PlaybackSession` + `LivePlaybackHandle` contract (`cloud_terrastodon_ctmp_vox`, `cloud_terrastodon_shell`, `cloud_terrastodon_ui_egui`):**
   - Wire `PlaybackStatus`, `PlaybackInterruption`, and `LivePlaybackHandle` over generic `CtmpCall` control messages (`Pause`, `Resume`, `SetVolume`, `SetGain`, `Interrupt`, `ClearQueue`), with spoken-offset reporting into Agent Chat on barge-in/interruption.
4. **Slice 2.4d — `Teamy Transcriber` & `Teamy TTS` companion daemon contract (`UtteranceTimeline`, recording/document/window commands, and end-to-end offline fake-provider voice loop tests):**
   - Implement `UtteranceTime` (`Exact` vs. `Bounded`), `--after <ts> [--include-bounded]` slicing, recording/document/window command schemas, and end-to-end offline integration tests with synthetic CTMP provider fixtures covering barge-in, per-utterance errors, pause/resume, and daemon revocation.

---

## 5. Verification gates

- Multi-mod `ProviderDaemonPool` runs two independent mock CTMP daemons concurrently under different principals without evicting one another, verifies bundle SHA-256 and `describe()` before dispatch, and terminates + revokes live handles immediately on mod revocation.
- Generic `CtmpCall` rejects schema-mismatched requests/items against `TypeGraph` and delivers bidirectional `CtmpControlMessage` (`Pause`, `Resume`, `Cancel`, `Command`) deterministically.
- `PlaybackSession` tests verify `Queued -> Playing <-> Paused -> Interrupted { char_offset, spoken_prefix, remaining_text }` on both explicit interrupt and `LivePlaybackHandle` drop/revocation.
- `UtteranceTimeline` tests verify `Exact` vs. `Bounded { not_before, not_after }` slicing with and without `--include-bounded` (never fabricating exact timestamps from hourly chimes).
- Streaming pipeline tests verify stage-ordered `new` vs. `snapshot`, bounded concurrency + cooperative draining on error/cancel in streaming `map`, `pause`/`resume` vs. `cancel`, and `ollama run` continuing cleanly after a per-utterance `Err`.
- `./check-all.ps1` exits 0 cleanly.
