# Voice, Companion Mod Daemons, Generic CTMP Vox Dispatch, and Streaming Ergonomics Specification (Phase 2.4)

**Status:** Locked design spec (grilled + multi-model preflight audited on 2026-12-16)  
**Working branch:** `feature/ctmp`  
**Parent roadmap:** [feature-ctmp-stabilization-and-redesign.md](feature-ctmp-stabilization-and-redesign.md)  
**Depends on:** [authorization-engine-v2-spec.md](authorization-engine-v2-spec.md) (`CallerPrincipal`, `LiveHandle`, `LiveHandleRegistry`, `ValueProvenance`)  
**Required before:** Expanded mod reflected UI in [reflected-ui-omnibar-spec.md](reflected-ui-omnibar-spec.md) (generic `CtmpCall` v3 lands first!)

---

## 1. Purpose and locked design decisions

Phase 2.4 upgrades Cloud Terrastodon's CTMP mod runtime into a multi-mod managed daemon pool with one generic schema-driven Vox protocol (`PROTOCOL = 3`), first-class conversational voice lifecycles (`Teamy Transcriber` + `Teamy TTS`), and stage-ordered resilient streaming pipelines—incorporating every preflight safety and concurrency correction:

1. **Always one CT-owned managed daemon per mod (never per-chat); windows are mod domain commands:**
   - Replace the single global `WARM: Mutex<Option<ProviderSession>>` slot with **`ProviderDaemonPool` keyed by `(mod_key, activation_generation)`** — one managed headless daemon per active mod (preventing competing microphone/audio hardware captures when human sessions and multiple agent chats use `Teamy Transcriber` or `Teamy TTS`).
   - All principal isolation, authorization, permit expiry checks, and `LiveHandle` ownership are enforced per call at the host layer using `CloudTerrastodonExecutor::caller()`.
   - Windowed mods (like `Teamy Transcriber` / `Teamy TTS`) own their desktop windows internally and expose window-listing/focus/show/hide controls as regular CTMP manifest commands.
   - Update [docs/ctmp.md](../ctmp.md) (replacing the v2 single-invocation-per-process statement at line 110) and note that native CTMP mods are installed trusted local binaries bound by SHA-256 + manifest pinning (adversarial OS sandboxing is out of scope for native binaries in this phase).
2. **Pure generic schema-driven `CtmpCall` Vox RPC (`ctmp::PROTOCOL = 3`):**
   - Bump `crates/ctmp/src/lib.rs:30` `PROTOCOL` from `2` to `3` and retire bespoke `AudioService` / `AudioEvent` / `ProviderClient::status` cleanly (updating `check_status` and `examples/status_provider.rs` onto `CtmpService` / `CtmpClient`).
   - Define explicit Vox RPC service `CtmpService` / `CtmpClient`:
     - `describe() -> String` (verified byte-for-byte against pinned `Manifest` + `TypeGraph`).
     - `invoke(request: CtmpCallRequest, events: Tx<CtmpStreamEvent>, control: Rx<CtmpControlMessage>) -> bool`.
   - **Wire validation contract:** Add explicit JSON-vs-`TypeGraph` validation for request arguments, pipeline input, control payloads, streamed items, state updates, and terminal summaries—failing closed on opaque proxy shapes unless explicitly declared as `ArbitraryJson` or opaque wire bytes in the manifest.
   - **Non-overlapping `CtmpControlMessage`:** Remove variant ambiguity by making `Cancel`, `Pause`, `Resume`, and `Command` disjoint (`Command` rejects reserved names `"cancel"`, `"pause"`, `"resume"`), and declare supported control capabilities (e.g. `supports_pause: bool`) in the manifest so `stream pause` returns a clear unsupported diagnostic on producers that do not support pausing.
   - Propagate `ValueProvenance` cleanly through `CtmpStreamEvent::Item` and `StateUpdate` into `ShellStream` and `CliOutput`.
3. **Explicit `PlaybackSession` state machine + Level 1 `LivePlaybackHandle` with honest progress precision & supervised async shutdown:**
   - Model playback states: `Queued -> Playing <-> Paused -> Completed | Interrupted(PlaybackInterruption) | Failed`.
   - **Honest progress precision (preflight fix):** Model spoken progress as `PlaybackProgress::Exact { char_offset, word_index } | Bounded { last_completed_sentence_offset, estimated_char_offset } | Unknown` (depending on whether the TTS backend emits word/char alignment and accounting for audio-device buffer lead). Hard mod crash during playback transitions to `Failed` (never fabricating `spoken_prefix`).
   - `spoken_prefix` and `remaining_text` inherit the input utterance's `DisclosurePolicy` (never leaking a `Hidden` spoken string into model context via interruption reports).
   - **No `.await` inside `Drop` (preflight fix):** `LivePlaybackHandle` implements `LiveHandle` (`ResourceKind::LivePlaybackHandle`) with an owning lease + `Weak` registry entry. Synchronous `Drop` only signals an independent async playback supervisor (non-blocking channel send), while explicit `tts interrupt` / async teardown awaits the terminal `Cancelled { summary_json }` event with a bounded drain timeout.
   - **Acoustic / barge-in assumption:** Document explicitly that live barge-in either relies on headphones / OS acoustic echo cancellation (AEC) or hardware echo suppression; optional client-side VAD-start signal (`SpeechStarted` event) can trigger immediate barge-in rather than waiting for full utterance end.
4. **Unified `UtteranceTimeline` contract for `Teamy Transcriber`:**
   - Live runtime utterances carry `UtteranceTime::Exact(jiff::Timestamp)`; historical persisted markdown utterances carry `UtteranceTime::Bounded { not_before: Option<Timestamp>, not_after: Option<Timestamp> }` reconstructed from document-start headers and hourly chime anchors.
   - **Explicit straddling & ordering semantics (`transcriber utterances`):**
     - Supports both `--after <timestamp>` and ergonomic `--since <duration>` (e.g. `--since 5m`).
     - Default (`--include-uncertain=false`): returns only items guaranteed at/after cutoff (`Exact(t >= cutoff)` or `Bounded { not_before: Some(lo >= cutoff), .. }`).
     - With `--include-uncertain`: also includes items whose bounds straddle or could exceed cutoff (`Bounded { not_after: None | Some(hi >= cutoff), .. }`), clearly formatted for humans (e.g. `~14:00–15:00 (chime-bounded)`) and ordered deterministically by `(lower_bound_or_exact, sequence_index)`.
   - Exported manifest commands: `recording show|start|stop|toggle`, `document list|show`, `utterances`, `listen`, and `window list|show|focus|hide`.
5. **Stage-ordered streaming pipelines, bounded incremental scheduler, notebook stream fixes, and resilient `ollama run`:**
   - Evaluate `new` and `snapshot` strictly at their pipeline stage position (updating `stream_pipeline.rs:314-336` order-insensitive tests to cover explicit stage ordering).
   - Replace unbounded `futures::stream::buffered(usize::MAX)` in streaming `map` with a **bounded incremental streaming scheduler** (explicit concurrency cap, backpressure, linked child `CancellationScope`s that drain admitted required work on error/cancel, and bounded `StreamHistory` retention).
   - Distinct `stream pause` / `stream resume` vs. `cancel` (`CancelCommand` fixed to output `String`, retiring `ask_by_default` via Phase 2.1 rules).
   - `ollama run` in streaming mode emits per-utterance `Result<OllamaTurnOutput, OllamaTurnError>` items so one model/tool error never tears down the live voice loop.
   - Close Track 1 audit stream/notebook defects: fix `"Detach from cell"` (`notebook_cell.rs:966-974`) dropping `live_output`/`runtime_approvals`; align `NotebookRunAll::stop` and `NotebookRun::cancel` on `Background` cells; fix one-shot `ct shell` `terminal_stream::invoke` defeating the `background` guard and mid-pipeline `background` dropping downstream stages; remove hardcoded `ornith-1.5:9b` from `live-voice.notebook.json`.
   - Track release-hygiene prerequisite: replace local `vox` / `vox-stream` path pins in `crates/ctmp_vox/Cargo.toml` before publishing `cloud_terrastodon_shell`.

---

## 2. Protocol and domain types (`cloud_terrastodon_ctmp`, `cloud_terrastodon_ctmp_vox`, `cloud_terrastodon_shell`)

All production types follow [AGENTS.md](../../AGENTS.md) (one type per file, Facet-only, `#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]` on wire structs).

### 2.1 Generic CTMP v3 wire types (`cloud_terrastodon_ctmp` + `cloud_terrastodon_ctmp_vox`)
```rust
#[derive(Debug, Clone, PartialEq, Eq, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct CtmpCallRequest {
    pub command_path: Vec<String>,
    pub arguments_json: String,
    #[facet(default)]
    pub pipeline_input_json: Option<String>,
    pub streaming: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct CtmpItemError {
    pub code: String,
    pub message: String,
    #[facet(default)]
    pub retryable: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum CtmpControlMessage {
    Cancel {
        #[facet(default)]
        reason: Option<String>,
    },
    Pause,
    Resume,
    /// Schema-validated mid-flight command (rejects reserved names `cancel`/`pause`/`resume`).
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
    Item(Result<String, CtmpItemError>),
    StateUpdate {
        type_name: String,
        payload_json: String,
    },
    Diagnostic(String),
    Progress { items: u64, bytes: u64 },
    Completed {
        #[facet(default)]
        summary_json: Option<String>,
    },
    Cancelled {
        #[facet(default)]
        summary_json: Option<String>,
    },
    Failed(String),
}
```
- `CtmpService` / `CtmpClient`: single Vox RPC trait with `describe() -> String` and `invoke(request: CtmpCallRequest, events: Tx<CtmpStreamEvent>, control: Rx<CtmpControlMessage>) -> bool`.

### 2.2 `PlaybackProgress`, `PlaybackInterruption`, `PlaybackStatus`, and `UtteranceTime`
```rust
#[derive(Debug, Clone, PartialEq, Eq, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum PlaybackProgress {
    Exact {
        char_offset: usize,
        #[facet(default)]
        word_index: Option<usize>,
    },
    Bounded {
        last_completed_sentence_offset: usize,
        #[facet(default)]
        estimated_char_offset: Option<usize>,
    },
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct PlaybackInterruption {
    pub progress: PlaybackProgress,
    pub elapsed: std::time::Duration,
    #[facet(default)]
    pub spoken_prefix: Option<String>,
    #[facet(default)]
    pub remaining_text: Option<String>,
    #[facet(default)]
    pub disclosure: DisclosurePolicy,
}
```
- `UtteranceTime`: `Exact(jiff::Timestamp)` | `Bounded { not_before: Option<jiff::Timestamp>, not_after: Option<jiff::Timestamp> }`.

---

## 3. Explicit state machines

### 3.1 Single-daemon-per-mod `ProviderDaemonPool` lifecycle

```mermaid
stateDiagram-v2
    [*] --> Stopped
    Stopped --> Starting: First authorized CtmpCall for (mod_key, activation_gen)
    Starting --> VerificationFailed: Bundle SHA-256, PROTOCOL==3, or describe()!=Manifest mismatch
    VerificationFailed --> Stopped: Kill child & release file locks

    Starting --> Ready: Verified Vox CtmpClient established
    Ready --> Ready: Serve concurrent CtmpCalls across principals (per-call CallerPrincipal auth & LiveHandle ownership)
    Ready --> Draining: Idle timeout elapsed with zero active calls & zero LiveHandles
    Draining --> Ready: New authorized CtmpCall arrives before shutdown
    Draining --> Stopped: Graceful exit & lock release

    Starting --> Revoked: Mod revoked during start
    Ready --> Revoked: Mod revoked/disabled in ModStore OR process crash
    Draining --> Revoked: Mod revoked/disabled in ModStore
    Revoked --> Stopped: Cancel all calls, revoke LiveHandles, terminate child, bump activation_gen
```

### 3.2 `PlaybackSession` & supervised async shutdown lifecycle

```mermaid
stateDiagram-v2
    [*] --> Queued: tts speak submitted over CtmpCall (LivePlaybackHandle lease minted)
    Queued --> Playing: Backend starts audio output
    Queued --> Interrupted: Cancel/Interrupt/ClearQueue before start (PlaybackProgress::Exact{0})

    Playing --> Paused: CtmpControlMessage::Pause
    Paused --> Playing: CtmpControlMessage::Resume
    Playing --> Playing: Command(set-volume / set-gain)
    Paused --> Paused: Command(set-volume / set-gain)

    Playing --> Completed: Utterance finishes -> CtmpStreamEvent::Completed
    Playing --> Interrupted: Barge-in / Cancel / supervisor drop-signal / revoke -> bounded drain -> Cancelled(PlaybackInterruption)
    Paused --> Interrupted: Cancel / supervisor drop-signal / revoke -> bounded drain -> Cancelled(PlaybackInterruption)

    Queued --> Failed: Synthesis error or hard mod crash
    Playing --> Failed: Device error or hard mod crash (no fabricated spoken_prefix)
    Paused --> Failed: Hard mod crash

    Completed --> [*]
    Interrupted --> [*]
    Failed --> [*]
```

### 3.3 Resilient live conversational voice loop

```mermaid
stateDiagram-v2
    [*] --> Listening: transcriber listen stream opened (UtteranceTime::Exact)
    Listening --> ProcessingUtterance: Utterance arrives -> ollama run in bounded linked child scope
    ProcessingUtterance --> SpeakingReply: Ok(reply) -> PlaybackSession (LivePlaybackHandle)
    ProcessingUtterance --> Listening: Err(turn_error) -> emit Result::Err item & surface diagnostic (stream stays alive)

    SpeakingReply --> Listening: Playback Completed
    SpeakingReply --> BargeIn: SpeechStarted / new utterance OR user Interrupt/Pause
    BargeIn --> Listening: Send Cancel -> supervisor drains PlaybackInterruption (respecting DisclosurePolicy) -> process new utterance

    Listening --> Paused: stream pause (when manifest supports_pause)
    Paused --> Listening: stream resume
    Listening --> Stopped: cancel / CancellationScope -> drain active child scopes & preserve StreamHistory
    Stopped --> [*]
```

---

## 4. Verification gates

- `ProviderDaemonPool` shares one managed daemon per `(mod_key, activation_generation)` across human and multiple agent chats (zero duplicate mic/audio captures), enforces per-call `CallerPrincipal` auth, handles revoke-during-start, and terminates + revokes live handles immediately on mod revocation.
- Generic `CtmpCall` (`PROTOCOL = 3`) validates request/control/item/summary JSON against `TypeGraph` (failing closed on unmodeled opaque proxies), rejects reserved names in `Command`, and replaces `AudioService` / `Status`-only dispatch.
- `PlaybackSession` tests verify `Exact`/`Bounded`/`Unknown` progress, `Failed` on hard mod crash, inherited `DisclosurePolicy` on `spoken_prefix`/`remaining_text`, and non-blocking `Drop` → supervisor async drain.
- `UtteranceTimeline` tests verify `--after` and `--since` with and without `--include-uncertain` on `Exact` + straddling `Bounded` entries.
- Streaming tests verify stage-ordered `new`/`snapshot`, bounded incremental streaming `map` with cooperative draining on blocked consumers/errors/cancellations, `pause`/`resume` vs. `cancel`, `"Detach from cell"` preservation, `NotebookRunAll::stop` consistency, and `ollama run` continuing cleanly after per-utterance `Err`.
- `./check-all.ps1` exits 0 cleanly.
