# Streaming operations and notebook execution

**Status** — Active, 2026-12-13. Streaming discussion Q1–71 confirmed. The earlier [CTMP milestone](ctmp-implementation-plan.md) has its own question numbers and completion evidence.

**Resume here** — Continue with live workload verification in phase 6. Use [ ] pending, [~] started, [x] verified and [!] blocked. Record evidence and outstanding checks beneath each heading.

**Verification on 2026-12-13** — 91 distinct tests passed across the two focused Cargo runs, counting repeated tests and the isolated companion child once. The execution, CTMP and mods run covered contracts, authorization, concurrent mapping, lifecycle and stream history. The host run covered streaming, the eleventh approval, registration, the Mods page, routing and the packaged companion test. The latter used an isolated profile, real packaged providers and a mock Ollama server. It checks both notebook examples during review. It caught missing leaf registrations for job and stream inspection. The shell now tests review of all four list and show commands, including the positional ID.

Live microphone capture, audible playback, a real Ollama model, Azure requests and an interactive GUI walkthrough remain unverified. The test runs used focused Cargo commands and did not run the entire packaging script.

## Baseline and boundaries

- Cloud Terrastodon (CT) at `D:/Repos/Azure/Cloud-Terrastodon` (HEAD `ae6ca09e`), Teamy Transcriber and Teamy TTS under `G:/Programming/Repos` (HEADs `5cda6a6` and `c5502b5`). All three are on `feature/ctmp` with staged changes beyond those revisions. Inspect the actual working trees. Preserve existing changes and staging. Use the normal TTS checkout.
- Follow each repository's instructions. Keep local path patches, existing toolchains and post-link packaging. No publishing. Stop immediately on disk exhaustion and wait for Teamy. Never clean up disk space yourself. Use the default CT target for the final build.
- The end-to-end goals are a continuous voice notebook and genuinely incremental Azure pagination. Use adapters during migration. The medium-term goal is first-class streaming throughout. Pi delegation may help with later mechanical conversions in the public repositories. Keep architecture and review under direct control. Do not rely on Antigravity credits.
- Current reference points include [CTMP contracts](../crates/ctmp/src/contract.rs), [CLI output](../crates/app/src/output/cli_output.rs), [provider sessions](../crates/shell/src/provider_session.rs) and the [finite voice example](../crates/ui_egui/assets/voice-reply.notebook.json). Preserve the timed example's use case as a regression scenario, updating its expressions for typed outputs as needed.

## [~] 1. Establish typed, shared results and execution ownership

**Q1–19, Q22–31, Q39, Q48–54, Q62–66.** Begin with [work tracking](../crates/command/src/app_work/app_work_tracker.rs), the executor and [shell variables](../crates/shell/src/shell_variables.rs).

- One execution model covers unit, a single value and many logical items. Keep unknown output metadata distinct. Export static success and error shapes, including domain errors, a general migration error and infallible operations. Adapt existing futures and collections. Preserve scalar identity and the difference between a single collection value and a stream of its elements.
- An admitted expression starts a hot job immediately. A stream is a typed, append-only history in memory with one producer and independent reader cursors. Keep all results, including while waiting for approval. Avoid per-reader copies. Drain credit-controlled transport independently of shell readers. Show retained size and lag. Never silently evict results.
- Allocate stable job, stream and message identities. Track causal references, originating invocation, permit and provider, ordered sequence numbers, per-batch reception time and logical item offsets. Share one arrival time within a batch. Preserve source times separately. Batches remain an optimization. A structured value may contain multiple independently readable stream handles, including nested streams.
- Explicitly model stream transitions from open to completed, cancelled or failed. Retain partial history and terminal cause. Jobs separately represent scheduling, running, waiting for input or approval, cancelling and terminal outcomes. Model a suspended row separately when sibling rows can still run. Track detachment independently of producer termination.
- Cells, variables and consumers own handles. Assignment aliases share a run. Rebinding, rerunning or `var unset` releases that owner's reference. Existing subscribers keep their original run. Final owner release requests cooperative cancellation through linked Teamy scopes. Indexes and internal bookkeeping must never accidentally keep producers alive.
- Expose `job list/show` and `stream list/show` with cross-links. `cancel` (alias `stop`) targets the producer explicitly. Cancelling a consumer releases its subscription and cancels its own children. Never cancel a shared upstream solely because one reader leaves.

**Proof** — Add deterministic tests for simultaneous subscribers, replay after completion, final-owner cancellation, a reader joining during append, a failed producer with retained history, aliases surviving reruns and a stalled reader. Run `cargo test --locked --offline -p cloud_terrastodon_execution --test stream_history` with the new tests. Verify the filter actually ran them.

## [~] 2. Plan and execute live shell expressions

**Q8–10, Q16–21, Q24–26, Q30–36, Q46–61.** Extend the [prepared expression](../crates/shell/src/cloud_terrastodon_prepared_shell_expression.rs), shape planner, row operations and shell registrations.

- Recognize `background` during planning, like `shape`. It schedules the whole expression in notebooks, interactive shells and agent sessions. Once admitted, publish the typed pending handle and job identity atomically before advancing. Older completions cannot overwrite newer assignments. A sleep inside that expression runs in the background. Readiness checks and foreground sleeps belong in later cells. A one-shot CLI process needs a living host for surviving jobs. Diagnose unsupported detachment explicitly.
- Replay from the beginning by default. `new` follows items after the cursor established at evaluation. `snapshot` freezes the available prefix. Use sequence boundaries even on equal timestamps. `first` counts logical items, releases early and leaves other owners intact. `last`, `count` and full sorts wait for the end. Use `snapshot | last 5` for recent history. Defer optional aliases and raw batch inspection.
- Evaluate a transformation once, retain its output and never repeat effects when a second reader subscribes. Braces describe work evaluated per input. Keep `$0` bound to the actual entire input stream and `$_` to the current item. Respect nested bindings, repeated keys and account associations. Keep map's key/value pairs and select's projections. Never implicitly invoke a scalar operation once per row.
- `map` / `%` publishes in completion order by default, superseding ordered delivery. `--stable` preserves input order. It does not serialize effects. Keep `--throttle-limit` and `--no-parallel`. Keep backlog in the retained input. Publish child handles as soon as available. Flatten explicitly. Normal failures abort related work and retain published results.
- Fallible items are ordinary `Result<T,E>` values. A producer can emit Ok, Err, Ok and close normally. A failed page can yield an Err and end pagination. Errors remain local to the child stream that produced them. Engine failures such as a provider crash, invalid wire data, denial and cancellation stay distinct. A typed Err alone does not fail Run All.
- `try` extracts one layer of Result or Option. Err or None fails the consuming execution. This supersedes the proposed catch block. No implicit unwrapping by select. Bodyless `?` / `where` yields Ok payloads, Some payloads or true Booleans. Reject other types. Preserve explicit predicates. Start `match Ok` / `match Err` with typed variant extraction using [where-variant](../crates/shell/src/where_variant_command.rs). Defer exhaustive pattern syntax. Generic operators count all items.
- Test `Ok(A), Err(E), Ok(B)` with count 3, filtered count 2, matched error count 1 and early failure on try. Test nested Result/Option, rejection of invalid fields before dispatch, reversed completion with both ordering modes and subscription without repeated side effects.

**Proof** — Run `cargo test --locked --offline -p cloud_terrastodon_shell --lib stream_` and `cargo test --locked --offline -p cloud_terrastodon_execution --test map_concurrent_tests`. Review existing order assumptions and update [shell documentation](cli-egui-parity.md).

## [~] 3. Unify approvals and make suspended work resumable

**Q37–46.** Reconcile the [notebook grant code](../crates/ui_egui/src/notebook_cell/notebook_cell_approval.rs) and [Agent Chat draft](../crates/ui_egui/src/agent_chat/agent_chat_permit_draft.rs) through one reflected per-stage builder, editor, validation and decision path.

- Keep principal, scope, lifetime, call budget, timeout and argument constraints independent. Separate human and agent grants by default. Support cell run, cell, notebook, all notebooks and global scope, plus agent tool call and turn where applicable. Session expiry differs from persistent notebook grants. Strictness presets change real fields. Show custom settings without inventing a numeric policy.
- Scope cell permits by notebook and cell IDs, since forks reuse cell IDs. Edits retain matching grants unless bound to the reviewed expression. Each play creates a distinct run ID. The original job retains run grants through reruns until termination, expiry or revocation.
- Keep exact build, operation, effects and argument checks. Allow exact, unrestricted and validated field predicates, e.g. text starts with “hello” and backend equals Windows. Evaluate future inputs at dispatch. Preserve the caller and all authorization checks inside braces. Remove blanket read-only restrictions on manual nested commands. Automatic previews remain safe and cannot solicit input or perform writes.
- Inspecting or previewing spends no uses. Atomically consume once per admitted call. Exhaustion suspends affected work, retaining its cursor. Resume exactly once after approval. Explicit denial stops the pipeline. Report structured failure if no approval UI is available. Support revoke alone and revoke with cancellation of work using that grant.

**Proof** — Run `cargo test --locked --offline -p cloud_terrastodon_execution --test operation_authorization_tests` and focused headless egui tests. Race two calls against one use, exercise an eleventh call after a ten-use permit, reject a changed constraint and test persistence, fork isolation, cross-origin separation, reruns and revocation.

## [~] 4. Cut over CTMP and both companions

**Q15, Q23, Q29, Q39, Q48, Q53, Q62–67.** Bump [the original protocol](../crates/ctmp/src/lib.rs) deliberately. Keep version diagnostics and inspection of older registrations. Reject incompatible execution before launch. Replace the single-exchange audio path and status-only Vox restriction. No legacy invocation fallback. Migration adapters belong inside the new execution model.

- Extend the offline type graph and post-link export with typed errors, cardinality, nested stream references and input contracts. Preserve exact registration checks, version permits and dependency inventories. Use owned wire descriptors and values. Keep Vox transport separate from the contract crate.
- Correlate typed result batches, tracing, progress, cooperative cancellation and terminal outcome by invocation. Ensure final data drains before terminal delivery. A broken connection cannot masquerade as clean completion. Route provider logs into the originating run even after background launch. Keep diagnostics separate from results.
- Report cumulative logical units, bytes processed and any independently known totals. Distinguish bytes processed from bytes transported. Derive throughput from elapsed time and counter deltas. Show human-readable sizes, durations, remaining amounts and separate item/byte ETAs when computable. Keep counts and rates visible with unknown totals. Never invent a percentage or divide by zero.
- Remove implicit five-second shell capture and fixed invocation timeouts that preclude continuous work. Support explicit durations, applicable execution timeouts, words and phonemes. Publish finalized utterances incrementally. Preserve the text returned by successful TTS playback. Test both companions with the host. A helper may serve several jobs.
- Support linked Teamy cancellation across the boundary. Preserve the terminal's cooperative first Ctrl+C and rapid second-press escalation. In egui provide Cancel, Detach and Force terminate via Stop and its context menu. Detachment keeps unconfirmed work visible. Scope forced termination to owned processes and surface shared-job consequences before escalation.

**Implementation evidence** — The two default CUDA debug builds succeeded. The shared CTMP v2 Vox service implements typed audio results and an invocation-specific cancellation channel. Packaging used fresh staging copies in `D:/Repos/.ctmp-companions/stream-1797203475957` with adjacent inventories of 3 Transcriber DLLs and 24 TTS DLLs. Verified each export with `--ctmp-export | Out-String | ConvertFrom-Json`. This matters for the GUI-subsystem Transcriber process in PowerShell. The capture duration is optional with no shell default. TTS uses a local Cargo manifest for the unchanged sibling broker SDK sources at 80fc469 to resolve the Weavy links conflict. No PATH changes or new user permits.

**Proof** — Build each companion with `cargo build --locked --offline` in its configured environment. Package trusted linked artifacts following [CTMP instructions](ctmp.md). Extend `tools/test-ctmp.ps1` and run `./tools/test-ctmp.ps1 -Companions $companions -Scratch $scratch` with fresh isolated profiles and staged companion directories. Test disconnect, multiple subscriptions, partial failures, cancellation during silence, logs before completion and incompatible versions.

## [~] 5. Deliver live presentation, Run All and pause

**Q9–11, Q16–29, Q51, Q55, Q61, Q64–65, Q68.**

- Run code cells sequentially, skip Markdown, await foreground completion, advance after background admission. Stop launching on failure or denial, including a late failure from an earlier job in this run. Keep unrelated jobs alive. Preserve run IDs for routing events after reruns. Keep independent notebook tabs isolated.
- Q69–70. Add a foreground `pause` operation with `Effect::Solicit` immediately before shutdown. Present a labelled Continue button bound to this run, await its response asynchronously, keep other jobs live. Reuse the interaction pattern for future prompts and pickers, implement only pause now. No auto-evaluation. Cancelling, dismissing or receiving a late failure stops progression. Ignore stale clicks. Interactive terminal waits for explicit input. Fail clearly without a responder. See [Agent Chat's asynchronous review](../crates/ui_egui/src/agent_chat/agent_chat_tool_handler.rs).
- Render incrementally with elapsed time and progress. Show separate default successful and error Facet tables with independent filters, grouping and sorting. Preserve original sequence and provenance for inspection. Render terminal presentation lazily. Keep tracing on stderr, data on stdout. Support JSONL as the redirected streaming default and JSON as a single incrementally written document.
- Terminal policy B emits all results and exits nonzero for an Err in the final declared top-level Result items. No recursive error search. Explicit filtering, matching and counting can handle Err as data. Explicit try exits early. Preserve useful payloads on deferred failure.

**Proof** — Run `cargo test --locked --offline -p cloud_terrastodon_ui_egui --lib stream_` with new headless tests. Test double-click, rerun, late failure during pause, denial and stopping Run All. Verify partial output, final status and per-line PowerShell JSON consumption with mixed results.

## [~] 6. Prove both workloads and finish the migration inventory

**Voice** — Add a continuous example beside the timed scenario. Each line below is a proposed separate cell. Verify syntax, typed text projection, actual model availability and permissions before shipping. Use a headset to prevent speaker feedback. The original model name comes from the existing example.

```text
$heard = transcriber microphone transcribe words | background
$replies = $heard | ? | map --stable { $_ | ollama run ornith-1.5:9b } | background
$spoken = $replies | select value | ? | map --no-parallel { $_ | tts say } | background
job list
stream list
pause "Continue to stop listening"
$heard | cancel
$heard | snapshot | ? | last 5
```

Verify the mapping syntax binds the current row to the scalar command. Exercise several questions, live diagnostics, an approval pause, independent readers, no repeated effects and orderly shutdown. Q71. Stopping the microphone closes its stream after accepted data. Consumers drain and finish pending replies and playback unless explicitly cancelled themselves. Retain the final snapshot. Check remaining jobs.

**Azure** — Migrate [resource group listing](../crates/azure/src/azure_resource_group_list_request.rs) from collection to genuinely incremental pages through [Resource Graph](../crates/azure/src/resource_graph_helper.rs). Verify first-page display before completion, no duplicate downstream effects on retries, interruption and retained partial history. Use authorized nonproduction data only. Record which checks were live.

**Finish** — Update the notebook examples and docs, inventory operations still using adapters, and track first-class migration by family. Run focused checks above, `git diff --check` and a final ordinary `cargo build` from the CT root for `cargo run`. Record remaining hardware or service limitations explicitly. A passing fixture alone cannot establish a live voice or Azure demonstration.
