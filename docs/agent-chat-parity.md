# Agent Chat behavioral parity

**Status** · Active · 2026-12-14 · `feature/ctmp` · `D:/Repos/Azure/Cloud-Terrastodon`

## Outcome

All chats and direct navigation open one standalone durable chat resource. Egui, CLI and explicitly assigned notebook drivers advance one state machine. Conversation and the read-only Rich revision view share rendering. A change to a tool result, copy format or permission rule should have one implementation and a test that reaches it through the durable path.

Keep [the standalone decisions](agent-context-and-window-control.md#standalone-agent-chat-design) including explicit IDs, step and wait, exclusive ownership, pause, steering, drafts, forks, revision history, resumable decisions and interruption without blind retries. Context edits are deliberate. A successful account lookup must never silently discard a failed pipeline listing. A rewrite changes the next inference context and preserves the audit record. Replaying a revision must never dispatch a command.

## Why the split survived

Compare `f8a777ed` with `13e62223`. The latter includes the inline builder fix in `4fdf5f7a` and the revision tabs. Start from those fixes.

- [Standalone routing](../crates/ui_egui/src/agent_chat/agent_chat_ui.rs) opens the durable resource. [The notebook pane](../crates/ui_egui/src/notebook_ui.rs) still enters `show_paired_agent_chat_pane` and creates an `AgentChatThread`. The old thread owns behavior that standalone users cannot reach.
- [Transcript copy](../crates/ui_egui/src/agent_chat/agent_chat_transcript.rs) walks thread entries. [Durable rendering](../crates/ui_egui/src/agent_chat/durable_chat.rs) already shares `show_transcript` between Conversation and Rich, but walks snapshot messages and a pending batch. Copying history through a revision exports events. These are three different inputs.
- [The previous budget](../crates/ui_egui/src/agent_chat/agent_tool_result_budget.rs) tracks measured consumption, reserve and per-result allowances. [The durable driver](../crates/shell/src/agent_chat/chat_driver.rs) takes a byte prefix and adds a suffix outside the cap. [Chat usage](../crates/shell/src/agent_chat/chat_usage.rs) estimates text and omits tool definitions. Testing only the earlier budget cannot catch divergence.
- [The existing store test](../crates/shell/src/agent_chat/chat_runtime_tests.rs) exercises stale decisions and complete batches. [The pipeline widget tests](../crates/ui_egui/src/agent_chat/agent_chat_pipeline_review.rs) exercise the editor. Both can pass while a route bypasses the editor entirely.

## Shared contracts

1. `ChatStore` owns durable records. One driver handles execution, approvals, result disclosure, context and limits. Keep runtime shell handles and in-flight previews scoped to their owning host. The UI subscribes to updates. Reading history requires neither the host nor Ollama.
2. Project stable IDs and ordered records for a particular revision. Distinguish **local transcript**, **working context**, **actual submitted request**, and **event history**. The last request may predate the final assistant message. A proposed reply may never have been sent. Never reconstruct an old request from today's settings or substitute a local result when model text is missing.
3. Use one egui transcript widget with explicit live and read-only inputs. Only the live variant accepts a dispatcher and a pending decision. A historical revision cannot render an active approval, composer, or execution control, even at the current revision. Allow safe selection, inspection and copy. Keep Rich and JSON on the same revision. Label JSON as the full local snapshot, including private records.
4. Resolve call associations once by ID, including repeated expressions, pending batches and edited messages. Keep actual approvals and execution outcomes attached to their original proposals. A rewritten message with a reused ID must never inherit an unrelated result or grant. Index once per revision and avoid serializing large results on repaint.
5. Move reusable behavior into the domain. Keep palette, egui layout, clipboard delivery and texture handles in egui. A second temporary thread reconstructed from a snapshot would retain the split.

## Confirmed decisions, Q1–Q4

- **Copy conversation** · Start with the current context window, or the selected revision when browsing history. Filter to the current selection by stable ID, then choose the representation. Offer messages alone, model-visible tool text, full local tool output, summaries, and available shapes. No mode adds back an excluded exchange. To recover it, select a revision where it was present. Copying the actual last request and exporting the event history are separate, explicitly named actions.
- **Result lifetime** · Persist the rendered local text and the exact model-visible reply alongside the call metadata. Typed rows, schemas, sorting, live handles and jobs stay in the owning session. After restart, display and copy the saved text, explain which live features have expired and never rerun the command to reconstruct them. A stale numeric result index must never resolve to a different call in a new session.
- **Standalone chats** · Remove the paired notebook chat pane and its entry points. Opening a notebook never creates or links a chat. Agents can still edit notebooks through ordinary commands and a notebook can still drive a chat by explicit assignment.
- **Oversized results** · Send a notice only, for both text and structured data. Include the estimated size, applicable allowance and actionable commands for requesting a small sample and inspecting the shape. Insert the actual saved result identifier. No leading fragment, row sample or other data goes in this notice. A denial is a separate outcome and must never offer a way around disclosure policy.

### Recovering a result without repeating the operation

[Saved results](../crates/shell/src/shell_tool_results.rs) are live typed values. For a live list at index 3, suggest `tool-result show 3 | shape` and `tool-result show 3 | limit 3 | as json`. For multiline text, suggest `tool-result show 3 | lines | limit 3`. Apply normal disclosure checks to every follow-up. Check the actual input type before offering a command. A single long line or very wide row can still exceed the allowance.

The [as command](../crates/shell/src/as_command.rs) changes presentation. [Limit](../crates/shell/src/limit_command.rs) takes a positive row count and defaults to one. Its former 25-row cap was independent of the agent's sharing budget. [Lines](../crates/shell/src/lines_command.rs) splits actual text, trims whitespace and discards empty lines.

For a saved string, use `tool-result show 3 | substring --start 0 --length 100` for a bounded excerpt or `tool-result show 3 | chars | limit 100` for character rows. Both use Unicode scalar values. For typed collections, select and limit rows before rendering. The remaining recovery work includes resolving the original saved call by ID and supporting stored text after restart. Advertise only commands that work for that result.

## Implementation sequence

Use `[ ]` for planned, `[~]` for started, `[x]` for verified, and `[!]` for blocked. Record commands, outcomes, commits and any blocker under each item. Begin with 1. Add failing tests for each missing behavior before changing its implementation.

### [x] 1. Protect the real app route

A and B passed on 2026-12-14 with ten shell tests and one standalone egui test. The latter uses the create destination, a reopened profile and two identical echo commands. It clicks Submit in the second batch and checks the stored approval and dispatch count. Before the fix, opening Rich with a queued message requested a run. The test now verifies read-only history both with and without a notebook driver.

Create a temporary profile and a real store through the same services the resource uses. Seed **typed** chat events to the model-generated proposal boundary. Advance a harmless local command such as `help list --short` through the real validation, review, execution and disclosure transitions with `ChatStore::drive` in step mode. Stop before another inference. Reopen the store midway. Do not mock transports, fabricate JSON responses, call Azure, or depend on a particular model answer.

Render the actual standalone route headlessly using egui AccessKit. Put identical commands in two batches, with only the second awaiting approval. Require one inline builder associated with the pending call, after its command and before the next message. Activate a real control by accessible name, inspect the resulting stored decision and verify no duplicate dispatch. Reopen the pending revision in Rich and assert there are no actionable review controls. Exercise the create/open route as well as the already-open resource.

**Verify with A and B below.** The route test must fail if the builder is removed, attached to the header or bound to the earlier call. Use semantic grouping or relative layout order, never fixed pixel coordinates or image baselines.

### [x] 2. Unify projection, transcript and copy

A and B passed on 2026-12-14. The page test from `e8243d8e` also clicks Copy conversation and checks the clipboard. The store test rewrites a context, reopens both revisions, verifies selection and edits, and tests a fresh live cache containing a different call at the same index. Use `ct agent chat transcript CHAT_ID --revision N --mode model` or `--mode messages|local|summaries|shapes`. Repeat `--message MSG_ID` for selection. Use `--request` and optionally `--omit-tools` for the recorded request. The CLI can only include live shapes in the process holding the values. Agents receive the redacted projection.

Build one ordered projection of the requested context. Keep queue, live status and event history separate. Retain Rich/JSON, Follow latest, historical event copy, per-bubble and paired command/error copy, Sent to model, all Q1 copy modes for selected and whole contexts, and actual request JSON with and without tool definitions. Expose equivalent exports via the shared domain to the CLI. Label sensitive local content.

**Verify with A and B.** Save a unique private value and a different model-visible notice, share another result, then replace context to exclude the first exchange. Verify every conversation copy mode omits the pair, even with a stale selection. Scrub back one revision and check model text versus local output. After reopening with empty caches, repeat the text checks, verify unavailable shapes are explicit and reuse the old index for a new result to catch incorrect associations. Compare actual request exports with the recorded input. Trigger Copy through the resource and inspect egui's emitted clipboard text.

### [x] 3. Make result sharing and limits consistent

A and B passed on 2026-12-14 after the transcript work in `bec802e0`. The durable driver tests check a denied result, a live and expired result, aggregate batch consumption, Unicode text, model overrides, runner headroom and actual recovery pipelines. Sharing inherits the profile and per-model limits unless the chat sets an override. Request assembly is testable offline. Event schema 3 permits an absent override. Replay accepts version 2 numeric limits as explicit overrides and appends version 3 events without rewriting old records.

Resolve chat overrides, model defaults, global settings and unknown-window fallback in one place. Show model maximum, requested context, loaded context, estimated use, last measured consumption and remaining allowance distinctly. Account for response reserve, prior results in this batch and explicit per-result limits. Respect changes before the next eligible call. Keep approval to execute independent from approval to share. Record both outcomes and the exact model-facing reply. Reserve space for a bounded notice even at zero payload allowance.

**Verify with A.** Step through two tools competing for the same remaining budget, a denied output, unknown runner size, a small result near capacity, long Unicode text and a large structured result. Assert the oversized replies contain no part of the data. Run the suggested commands against the saved result, count original dispatches and verify exactly one. Test a single long line and expired handles. Separate request assembly from local model discovery so the same production function can run offline. Compare persisted replies and next request input with the CLI and UI limits.

### [~] 4. Restore permission and recovery behavior

After limits commit `8b2cce3e`, `800e44ed` anchored turn permissions to the delivery event. `5cfd455f` connected the inline review, driver and GUI to the same process-local log per profile, importing persistent appends at each open. On 2026-12-14 A and B plus `operation_authorization_decision_log::tests::` and the focused shell, budget and builder checks passed 58 tests across the execution, shell and egui crates. Remaining work includes permission management on the durable page, input-bound review and sign-in recovery. Exercise these through the durable driver before retiring their legacy counterparts.

Share review preparation and dispatch between clients. Retain the inline stage builder, profiles, temporary read grants, revocation, argument refinement, transitive effect restrictions, expiry and use budgets. Scope a turn to an immutable identity through steering and context edits. Keep transient grants in their intended session across reviews. Persist pending decisions, revalidate at dispatch and preserve the sign-in and dynamic-input recovery paths.

**Verify with A and B.** A stale decision creates no permit. A one-use decision runs once across reopening. A changed effect or argument is rechecked. A temporary read grant never covers mixed writes. Test a bound pipeline input, steering, output denial and a second client observing the same decision. No command is replayed when sharing resumes.

### [ ] 5. Restore live features in standalone chat and retire notebook pairing

Restore live assistant updates, cancellation, tool details, live typed tables, collapsed virtualized tool logs with copy, diagnostics, token metrics, model selection, attachments, draft controls, explicit naming and automatic first-turn titles. Continue to support queueing, steering and the durable timeline. Resolve the title and navigation from the durable chat. Remove the paired chat tab, navigation, layout branch and thread creation. Resolve stale notebook chat routes to the notebook without creating a conversation.

**Verify with A, B and C.** Open a notebook, switch tabs and restore an old notebook route. Assert no new thread or inference. Run an explicitly assigned notebook driver against a standalone chat, then inspect that same chat in All chats. Check live partial output, a complete result, logs, cancellation, attachment preview and draft recovery.

### [ ] 6. Retire the second implementation and verify parity

Port surviving legacy assertions to the shared implementation before deleting duplicate thread state, handlers, budget calculations, rendering branches and unreachable tests. Keep useful pure widget tests. Version any changed storage format and document compatibility. Leave prior data untouched. Update the standalone guide with the supported controls and commands.

**Verify with A, B and C.** Inspect all production callers. No entry point creates a parallel execution engine. Run the broader focused checks in the [standalone guide](agent-context-and-window-control.md#verification-commands) after reviewing service access. Run `git diff --check` and finish with `cargo build`.

## Validation and exit criteria

On 2026-12-14 the debug build passed seven CLI checks in an isolated profile. After a context rewrite all five transcript modes omitted the removed message, which was still available at revision 6. The live window showed the same revision 11 in Conversation, Rich and JSON. Rich showed copy controls without a composer or execution controls. This sample used CLI-authored messages. The inline approval was exercised in B. A live pending review and the notebook checks in C remain outstanding.

**A — Domain.** Add tests with `chat_parity` in their names. Run from the repository root and check that each new test actually ran. Offline Cargo alone does not prevent service access.

```powershell
cargo test --locked --offline -p cloud_terrastodon_shell --lib -- agent_chat::chat_runtime_tests:: agent_chat::edits:: chat_parity
```

**B — Route.** Keep only a few headless checks at the integration boundary. Test access to controls, branch selection and emitted actions. Exercise the remaining permutations in A.

```powershell
cargo test --locked --offline -p cloud_terrastodon_ui_egui --lib -- chat_parity
```

**C — Live check.** Build and open an isolated CT window. Use the newly built executable and matching profile. Set `$chat` and `$windowId` to the test chat and process IDs. Wait for the requested view to render after each navigation. Capture a pending review, then the same revision in Rich and JSON. Use fresh filenames. Inspect the images manually and keep them local.

```powershell
$ct = '.\target\debug\cloud_terrastodon.exe'
& $ct agent window list
& $ct agent window navigate "chat/$chat" --pid $windowId
& $ct agent window capture conversation.png --pid $windowId
& $ct agent window navigate "chat/$chat/context/rich" --current --pid $windowId
& $ct agent window capture rich.png --pid $windowId
& $ct agent window navigate "chat/$chat/context/json" --current --pid $windowId
& $ct agent window capture revision.png --pid $windowId
```

| Entry point | Required observation | Evidence needed |
| --- | --- | --- |
| All chats and direct navigation | One live builder under the right proposal, working transcript copy and controls | A, B, C |
| Model context | Same revision in both tabs, correct model-visible text in Rich, no live controls | A, B, C |
| Notebook | No paired pane or implicit chat creation, explicit driver works | A, B, C |
| CLI and headless owner | Matching decisions, exports, limits and replay after reopen | A, C |

Completion requires evidence for every row. The earlier live inline fix and passing legacy tests are useful baselines. They cannot establish parity on their own.
