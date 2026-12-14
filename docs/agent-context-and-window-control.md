# Agent context and window control

See the [Agent Chat parity plan](agent-chat-parity.md) for differences between the earlier notebook pane and the standalone runtime, including which controls still need verification through the durable path.

**Resume standalone Agent Chat** · 2026-12-14 · `feature/ctmp` · [Decisions](#standalone-agent-chat-design) · [Implementation checklist](#implementation-checklist). Design recorded through Q54. The implementation checklist records runtime verification. The status and commands below also document the earlier window controls.

Work in progress on feature/ctmp. Keep a human-readable transcript and saved typed tool outputs separate from the model's working context. The Freehand paper (2612.02442v1, §3 and appendix B) motivates giving the model control over context between requests. Its results do not establish the best strategy for every local model.

## Status

- [x] Apply the chat profile during review and expose transitive effects in the permit editor. Explicit denials, stale snapshots, interactive operations and result disclosure stay independent. The existing permit snapshot checks the command and its children at dispatch. A permanent rule is a separate decision.
- [x] Add explicit working context operations. Preserve the local transcript and complete tool exchanges. Protect system instructions, user requests and final answers.
- [x] Add user-selected source root, bounded Rust source reads, local Vox listener, CLI dispatch, navigation, screenshot requests and chat export.
- [ ] Rerun focused tests after the window changes, then run the standard build. Validate against a new window with an isolated local profile. No live service calls are needed.

The first combined run passed 61 focused tests after correcting the Azure identity fixture and the catalogue's missing variable unset entry. This included grant expiry, mixed effects and explicit context removal. Later changes include the failed-preparation label, stronger identity assertions, repository access, async dispatch, the Vox listener and capture code. A separate shell-only test build pulled in a different set of features and was stopped before drive D filled up. Resume with the combined packages.

## Chat controls

In Permissions, **Read-only + Workspace Core** permits built-in reads and approved workspace operations. Choose **Command defaults** and **Permit reads for 15 minutes** for a temporary grant. It is local to this chat. Review still checks the time at each stage. A grant authorizes execution. Sharing the output has its own token ceiling and approval gate.

Model context shows the Ollama payload, including the results shared with the model. The conversation shows the local record. A successful account lookup says nothing about whether an earlier project query worked. Preparation failures are labelled for the model and no successful lookup implicitly removes them.

- `tool-result context-list` lists IDs and short previews. `tool-result context-show 3` reads the text of one exchange.
- `tool-result context-add "Found the required identity"` inserts a working note. `tool-result context-remove 3` removes a complete exchange or note. Both operations are writes subject to approval. Edits apply between a completed tool batch and the next request. Current calls cannot edit their own replies.
- `tool-result list` and `tool-result show 0` use a separate index for saved local results. Inspect smaller projections when a result exceeds the sharing budget.

## Desktop commands

Run from the same local application profile as the GUI. Use `--pid` when multiple windows are open. The listener issues a per-process token stored under the profile's temporary directory. Only use a private profile directory. Treat processes with access to that directory as trusted.

```powershell
ct agent repo set .
ct agent repo show
ct agent repo read crates/shell/src/agent_cli.rs --line 1 --count 30
ct agent window list
ct agent window navigate home
ct agent window navigate notebooks --current
ct agent window navigate "chat/$chat/context/rich" --current
ct agent window navigate "chat/$chat/context/json" --current
ct agent window move --x 80 --y 60
ct agent window capture window.png
ct agent window capture detail.png --region 0,0,320,180
ct agent window chats
ct agent window history <chat-id> --copy
ct agent window history <chat-id> --context
```

Use a chat ID for `$chat`. **Model context** opens in **Rich** by default and retains the selected revision when switching to **JSON**. Rich shows the conversation with model-visible tool replies. JSON retains the full local snapshot, including review records. To act on a pending request, open **Conversation** and use the permission builder under its tool command.

Navigation opens a fresh tab by default. An agent can request a page in its own window. Choosing a checkout, accessing other chats, moving the window and capturing it are user actions. Source reads accept relative Rust files under `crates/` with up to 300 lines per request. Capture uses the rendered client area in physical pixels. The calling CLI creates the PNG and refuses to overwrite an existing file.

## Standalone Agent Chat design

Q1–Q54 describe future work. The current window commands above still operate on in-memory egui threads. New command names in this section are proposed.

- Use one conversation runtime from egui and the CLI. Allow local hosting and Vox access to a running owner. A headless chat must appear in the same profile's chat list when egui opens.
- Give each resource a typed ID with a recognizable prefix such as `chat-<guid>` or `msg-<guid>`. Keep the prefix if the underlying ID is numeric. The system prompt includes the chat ID. Provide `ct agent chat current` for explicit discovery in a bound context. Require the ID on every command targeting a chat, even when the caller is an agent. Check the caller's access independently of the supplied ID.
- `ct agent chat send <chat-id> <text>` persists a pending message and returns its ID. A successful enqueue says nothing about delivery to a model. Represent delivery, failures and retries explicitly. An open GUI can advance the conversation. Without a GUI, `ct agent chat wait <chat-id>` performs the work. A pending message can outlive the sending process with no daemon running.
- `ct agent chat tool list <chat-id>` reports the tools advertised to that chat, currently `shell_execute`. `ct agent chat tool call list <chat-id>` returns full typed records with a compact table presentation. `show <chat-id> <call-id>` selects one. Include arguments, pipeline stages, permission decisions, execution outcome, available result, and what was shared with the model. A pending or denied call has an identity even if no result exists. Filter these records to find pending reviews. Saved rules remain a separate policy query.
- Keep a schema-versioned, append-only history. A timeline slider should reconstruct the transcript and the model's working context at any revision, including before and after a context removal. Preserve the exact model requests and delivered tool replies separately from local results. Preserve disclosure restrictions on historical reads. Replaying history must never rerun a tool or consume another permit.

### Execution and delivery (Q8–Q10)

- Only one process may advance a given chat at a time. If egui opens while a CLI owns a turn, it follows the events and can submit decisions to the owner over Vox. If the owner crashes during a tool call and the outcome is unknown, record the interruption and require an explicit retry.
- `ct agent chat wait <chat-id>` defaults to `yield = true`. When permission is required, preserve the pending decision and return a distinct needs-approval outcome with the chat, tool call and decision IDs. The user can respond via CLI or egui and resume with another `wait`. Use Figue's generated `--no-yield` to stay attached until a decision arrives. Both modes require the same approval.
- When a turn is busy, `send` queues a message for the next turn by default. Provide explicit queue and steer flags. Steering delivers the message at the next model request boundary. Record when a message was enqueued and which request first included it so the timeline can distinguish the two.

### Approval and scheduling (Q11–Q13, refined by Q19)

- Persist the chat, turn, call, stage and decision identities, the invocation under review and the decision history. GUI and CLI use the same permit and denial operations. Yielding a CLI client leaves the owning host able to continue at the approval boundary without rerunning completed effects. Recovery after losing the host depends on whether the decision requires live state. See Q19 below.
- With the default driver, `wait` advances the chat until idle, including work queued while waiting, subject to the approval yield above. Support narrower boundaries such as `--turns 1` and `--until-message <message-id>`. For a notebook-managed chat, see Q40.
- If a steering message misses the last request of a turn, queue it for the next turn. Keep the requested delivery mode and the actual delivery in the timeline.

### Drafts, queue and history editing (Q14–Q18)

Each chat can hold multiple durable drafts. Users and agents can compose text and ordered attachments over multiple CLI calls. Each draft has its own message ID. In egui the pencil selects which message the composer edits. Selecting a different draft leaves the previous one intact. A GUI thumbnail is a view of an attachment and can be regenerated after a restart.

| Action | Effect on delivery |
| --- | --- |
| Create or edit a draft | Keep it out of model requests until explicitly queued. |
| Edit queued messages | Move each selected message out of the queue into drafts. Editing B in A, B, C lets A and C proceed in order. |
| Pause the conversation (Q20) | Hold queued deliveries, new model requests and new tool calls. Let work already running finish. Resume explicitly. Cancellation is a separate action. |
| Finalize or reorder | Make finalized messages eligible for delivery and allow explicit queue ordering. |
| Cancel a queued message | Prevent delivery and record the cancellation. |
| Edit a message already included in a request | Append an edit in the same chat. Allow keeping later messages or removing them from the revised conversation. |

Drafts are visible to agents through the same domain operations used by the GUI. A chat's Drafts section can watch a selected draft read-only while another client edits it. Navigation identifies the chat, draft and intent (watch or edit). A “show me what you're doing” action opens the watch view. Subsequent CLI draft edits update observers through domain events.

### Draft editing (Q21, Q27)

Use an exclusive lock per draft. A CLI edit acquires it, checks the expected revision, applies the change and releases it in one invocation. There are no separate checkout commands. The GUI holds the same lock while editing. Saving and switching to watch mode releases it without queuing the message. Other drafts remain editable throughout. Serialize enqueue and edit so neither can silently supersede the other. A lock protects the write, while the revision check catches edits made since the caller read the draft.

Report a busy draft immediately by default. With `--wait`, wait for the lock and then check the revision again. Release locks when the editor disconnects or exits.

### Request history and concurrent edits (Q22–Q23)

Persist the exact context sent for each model request, including any historical shortened result or withholding notice. Keep execution and disclosure metadata, local rendered text and the exact model-visible reply. Typed values and schemas live in the owning shell session. After host loss, retain both text views and mark live-only features unavailable. The [parity decisions](agent-chat-parity.md#confirmed-decisions-q1q4) specify notice-only handling for oversized results and revision-scoped conversation copy.

Agents can author revisions including changes to user-role messages. Preserve the original request and the actor behind each revision. The role in the revised conversation and the identity of the editor serve different purposes. Keeping later replies does not imply that the model saw the revised text when it originally replied. Editing a transcript cannot manufacture a permit or erase a tool execution from the historical record.

Bind each response to its request and the exact ordered message versions used to produce it. If a user message A becomes A′ and the editor keeps reply B, the revised view shows A′ then B. Inspecting B's request still shows A. Track the active context revision separately from draft and queue activity so typing in a draft cannot invalidate an inference.

### Context drafts and commits (Q25–Q26, Q29–Q32)

A message draft composes one outgoing message. A context draft is a detached snapshot of the ordered model context at a chosen chat revision. Record the source revision and assign the draft its own ID. Later conversation activity never updates the snapshot. Multiple CLI invocations can inspect, preview and edit the draft, either message by message or by replacing its entire contents. Support typed input and structured import and export.

**Commit replaces the active context exactly.** Pin the submitted draft revision and validate the complete replacement, including tool call and reply pairing. Publish it atomically as a new chat revision. Nothing appended since the snapshot carries forward automatically. This includes the tool calls that composed and committed the draft, their replies and any other intervening messages. Preserve all of them in the audit history. Keep undelivered messages, draft storage, authorization and running jobs independent of context replacement.

The current Ollama loop awaits calls sequentially and applies pending edits after the whole batch. In the proposed runtime, a tool submits a commit instruction to the chat owner. The owner processes it once the submitting call returns, before building the next model request. Rewrites can take effect within a turn. Ordinary draft edits take effect immediately. Hold no conversation write lock across inference, approval or tool execution.

Keep a streaming response and an incomplete tool batch separate from editable history. Each inference retains its original request. Publish a complete assistant call and its matching replies together. An edit cannot retroactively change the inputs of a running inference or cause a historical tool call to execute.

Record the outcome separately from submission so a queued commit cannot be mistaken for an applied one. A failed validation leaves the active context intact and the draft available to fix. Show what would disappear in a diff against the current context. An agent that wants a reminder in its next request can explicitly include one in the draft.

An outstanding approval belongs to the exact invocation under review. Display and execute from that immutable record even if surrounding messages change. Rewriting “delete” to “list” in the user's message leaves the original deletion proposal pending. Replacing the actual invocation requires a fresh decision. Editing a historical representation has no effect on an execution or permit.

### Steering and continuation (Q35–Q37)

Allow the agent to return to an identical context and try again. A previously missing dependency might now be available. Keep elapsed time, cancellation and any configured execution quotas outside the editable context. Restoring a revision leaves those counters intact. Defer automatic loop detection until real usage demonstrates a need.

An agent can continue the current turn from the replacement context. An idle chat stays idle. A human steering message accepted before an agent's replacement takes effect must reach the model before it decides whether to proceed. Once the model has seen the message, it can still choose to commit the exact draft, including one that omits the steering message.

**Proposed ordering.** The chat owner orders steering submissions and commits atomically. Record which steering messages the request proposing the commit actually included. If a newer steering message arrived before publication, leave the draft intact, return a deferred result for that call and include the steer in the next inference. Require a fresh commit call to proceed. A steer accepted after publication goes into the next request against the new context. Ordinary queued messages still wait for their turn.

Allow a history query for original human-authored messages across revisions, including messages removed from active context. Filter by the recorded author of each version. A user-role message rewritten by an agent has a different author from the original. Retrieving history is an explicit tool operation.

### Time travel and forks (Q17)

- Inspecting a prior revision leaves execution untouched. Restoring a prior context or rewriting it records a new revision under the same chat ID. It remains possible to inspect the state immediately before the restore.
- Forking creates a new chat ID for independent execution. Start from the chosen context window and keep a backlink to the parent chat and exact source revision. Follow that link to inspect earlier history. Later edits to either chat must leave the other's context intact.
- Proposed storage: record revisions in order and periodically save a complete context snapshot. Reconstruct a revision from the nearest earlier snapshot and forward events. A fork can pin an immutable snapshot with references to shared message and attachment versions. Track the parent revision separately for navigation. Rebuild the current chat identity in the child's system prompt.

### Live shell sessions (Q19, Q24, Q28)

An egui process can host the runtime in process. For a persistent headless session, CT can start, discover and manage its own daemon. The client driving `wait` can exit independently of the host. An unprocessed message can still exist with no host running.

Keep live shell variables, streams and handles in memory by default. Losing the host cancels live operations. Preserve uncertainty about external effects and never automatically retry the command. The chat remains usable and the timeline retains what happened. Provide explicit data export and import for intentional persistence. Timeline inspection does not restore a microphone or restart execution.

Each chat owns a separate shell session, including forks hosted by the same process. A fork starts with a fresh shell by default. Copying state must be explicit and produce independent values. Use a notebook for intentional collaboration across chats.

Copy ordinary values independently. Allow snapshots of retained stream items and mutable values that support independent copying. Represent a copied job handle as closed in the child with its source identity and reason. The parent job can still be running. Exclude live connections and credentials.

### Delegating to a fork (Q29, Q33)

Agents can use the same fork, send, wait and message list operations as people, subject to authorization and limits on concurrency and delegation depth. The child owns its context, execution and shell. Reading a child's results does not merge either chat's history.

Use `ct agent chat message list <chat-id> --after <timestamp>` with an absolute `jiff::Timestamp`, for example `2026-12-14T15:30:00Z`. Return messages strictly after that instant. Filtering still works if the child removes the previously observed message from its context.

**Proposed polling behavior.** Also return a cursor based on the child's event sequence. It survives removal of the last observed message and distinguishes events with identical timestamps. Use message listing for new messages and a separate change query for edits and removals.

### Context usage and limits (Q34, Q38)

Expose the same controls to agents, CLI users and egui through shared operations. Proposed commands include the following.

| Command under `ct agent chat` | Behavior |
| --- | --- |
| `context usage <chat-id>` | Show estimated usage by message and category, total, remaining capacity and the last measured runner usage. |
| `context draft usage <chat-id> <draft-id>` | Estimate the draft with the same accounting and compare it with the active context. |
| `limits show <chat-id>` | Show model maximum, loaded runner allocation, requested context size, tool result share limit, remaining headroom and effective allowance. Identify inherited defaults and overrides. |
| `limits set <chat-id> …` | Adjust runner context and tool result sharing independently, select the model maximum or restore inheritance per setting. |

Distinguish estimates from runner measurements and requested settings from loaded settings. After a successful limit change, subsequent calls in the same batch see the new settings. Recalculate the allowance at the next tool result disclosure and use the requested context size for the next inference, even in the same turn. Report actual runner capacity separately. Past disclosures and in-flight model requests stay unchanged. Apply ordinary operation authorization to changes. Raising a token threshold leaves independent disclosure checks in force.

### Notebook-driven context monitoring (Q39)

Expose typed context usage updates to notebooks. Put thresholds, warning text, repetition rules and responses in editable cells. An agent can create or adapt a monitor using a recipe supplied by a skill, system prompt or example notebook. Starting a chat alone does not install a monitor.

For example, a notebook could warn once when usage crosses 80%, then wait until usage drops below 70% before warning again. This avoids repeated alerts when the warning itself consumes tokens. Attribute the message to its originating notebook, cell and run. Keep the actor who ran the cell visible independently of the message role. Use the caller's normal permissions for actions taken by a cell.

### Driving a conversation (Q40, Q46–Q48, Q52–Q53)

The host owns the conversation state machine. A driver decides when to advance it. By default egui drives an open conversation and the CLI can drive a headless one with `wait`. A notebook can take responsibility for driving a specific chat. While it does, opening the chat in egui lets the user observe and interact without starting another driver.

The notebook can inspect pending messages, edit them through the draft and queue operations, prepare context, then explicitly advance the chat. This gives it a chance to act before an inference without a separate hook system. An ordinary event subscriber only observes changes and has no guarantee it will act before the next transition.

Under `ct agent chat`, `status <chat-id>` exposes the current state, next action and revision. `step <chat-id>` **blocks by default** until one transition finishes or reports a boundary requiring intervention. This supersedes the asynchronous start proposal. A sequential loop receives the outcome before it can request another step. Use the existing shell `| background` when the caller wants concurrency. Notebook cell scheduling retains its own nonblocking start contract.

Return a typed outcome so a loop can advance on progress and stop on idle, pause, required approval, loss of ownership, cancellation or failure. A blocked call must expose its reason without resubmitting the same work. `wait <chat-id>` drives these transitions repeatedly with the Q9 yield behavior. A driver can inspect the proposed action before it runs. If an edit or steering message changes the action, return the current state for another decision. Hold no chat lock while the driver decides. The host enforces ownership, authorization and cancellation throughout.

Use typed states with the data required for each transition. A proposed call carries its original arguments. A pending review carries the exact invocation and decision ID. Only a validated, authorized invocation can reach dispatch. A result awaiting disclosure already has an execution outcome. Resuming disclosure must never dispatch that call again.

| Boundary | What the driver can do |
| --- | --- |
| Pending delivery | Inspect the queue and deliver an eligible message. |
| Ready for inference | Prepare the context, then request one generation. |
| Tool proposed | Inspect the raw proposal before validation or any permission prompt. |
| Validation | Check the tool arguments and command syntax. Return diagnostics on failure. |
| Authorization | Evaluate tool access, pipeline stages and any decisions required as inputs become known. Expose each pending decision to observers. |
| Execution | Dispatch the approved invocation once. Track progress and cancellation. |
| Result available | Review disclosure and prepare the exact reply for the model. |
| Delivery | Publish the complete exchange, then allow another inference or turn completion. |

Before dispatch the driver can proceed, reject with feedback, substitute a new proposal or supply skill instructions and request fresh inference. Keep the original proposal and its disposition. A replacement starts at validation with its own identity and needs its own authorization. A driver cannot edit an approved invocation in place.

When a driver requests fresh inference midway through a batch, retain completed replies. Mark each remaining unstarted call, including the triggering proposal, superseded and supply an explanatory tool reply for its original call ID. Close the batch with exactly one reply per call before asking the model again. Never treat a dispatched call with an unknown outcome as unstarted.

If the assigned notebook stops or fails, suspend advancement and show the reason. Opening egui must leave the assignment intact. Expose `driver show`, `driver set` and `driver reset` with an explicit chat ID. An independently running notebook can implement recovery using the same authorized commands. A reassignment must preserve pending reviews and the outcome of already dispatched work.

### Notebook sessions and runs (Q41–Q42, Q49)

Notebook execution belongs to the host. It continues when a tab is hidden, closed or navigated away from. A window can host sessions for its lifetime, or a daemon can host them independently. The notebook list should show host, session status, active runs and an estimate of retained shell memory where available. Reopening a notebook attaches to the existing session.

Today `NotebookRunAll` lives in egui and is polled by the UI. It captures cell order and source, waits for foreground work, and tracks background failures while launching later cells. Move scheduling into the shared runtime. The event log already represents cell moves and execution summaries. The shell already exposes cell list, show, add, update, remove and run.

`run-all` schedules the eligible cells in order and returns a run ID. `run-all --wait` waits for notebook idle. A cell that yields with `background` allows later cells to start while it remains active. Scheduled cells, running cells, a pending approval and a cell blocked on `pause` all prevent idle. A continuous background cell can therefore keep the wait open until cancelled. There is one wait mode and no separate `--drain`. Preserve the run outcome so reaching idle after a failure does not imply success.

| Proposed surface under `ct notebook` | Purpose |
| --- | --- |
| `create`, `list`, `show` | Manage notebook documents and inspect revisions. |
| `start`, `status`, `stop` | Manage a live session and inspect resource use. |
| `cell add`, `cell update`, `cell move`, `cell remove` | Edit and reorder cells by stable identity. |
| `cell start`, `run-all` | Return a run ID immediately by default. Support `--wait`. |
| `cell wait`, `cell cancel`, `wait`, `cancel` | Attach to or stop a specific cell run or run-all sequence. |

An active run keeps the source revision it started with. Editing changes the saved cell. To use the changed source, a person or agent explicitly stops the old run and starts a new one. Show when the running source differs from the saved version. A delayed cancellation targeting the old run must leave its replacement alone.

### Authorship and skills (Q43–Q44, Q50)

Notebook cells invoke the same chat commands as other clients, including submitting messages in any supported role and drafting or replacing context. Preserve the actual caller, notebook, cell and run independently of the model-facing role. A message labelled as a tool reply does not prove a command ran or grant a permit.

A basic chat can run without skills. A notebook driving the chat can implement skill discovery and selection. One proposed convention uses structured front matter in the first Markdown cell of a skill notebook. The driver lists candidate notebooks, recognizes the metadata, matches trigger phrases against pending user messages, visible assistant output or proposed operations, then reads relevant instructions before advancing the chat. The driver chooses the matching algorithm. Record which source revision supplied each insertion. Reading instructions and executing a skill's code cells are separate operations.

Teach discovery through built-in example notebooks and the system prompt. Keep metadata conventions, trigger logic and how instructions enter context programmable in notebook cells.

### Domain event streams (Q45)

Use a shared subscription mechanism with typed events per domain. Expose live changes as ordinary shell streams. Offer replay for domains that retain event history.

| Proposed command | Example events |
| --- | --- |
| `agent chat event watch <chat-id>` | Message queued, inference completed, approval requested, context replaced |
| `notebook event watch <notebook-id>` | Cell moved, run started, execution finished |
| `job watch <job-id>` | Progress changed, cancellation requested, job completed |
| `mod event watch` | Version discovered, permit revoked, active version changed |
| `window event watch <window-id>` | Tab opened, active tab changed, navigation changed |

### Storage cutover (Q54)

Use a single versioned chat format for CLI, shell, egui and notebook drivers. A breaking change is intentional. Bump affected schema versions and update all readers, writers, exports and fixtures together. Drop the earlier best-effort importer proposal. No legacy execution path or dual writes. Identify unsupported versions explicitly and leave incompatible files untouched. A schema cutover does not require deleting user data.

### Proposed implementation order (Q51)

1. **Prove one complete chat through CLI and egui.** Extract the shared state machine from the Ollama turn loop and egui tool handler. Start with a deterministic model and a local test tool. Create a chat, enqueue a message, inspect and step a proposal, resolve a review, finish the turn and export the exact model-visible exchange. Verify the same chat in egui. Keep the native egui driver.
2. **Exercise the real troubleshooting case.** Run the Azure DevOps pipeline listing with the standalone CLI. Compare the model requests, local results, permission decisions and disclosure limits. Identify the first point where the agent loses information or makes an incorrect choice.
3. **Enable notebook control.** Move scheduling to the host, expose cell and run operations, then implement an editable example driver. Run the same deterministic scenario through egui, CLI and the notebook. Compare transition order, decisions, execution count and model-visible results. Add skill discovery as an example once the basic driver works.
4. **Revisit application composition later.** Keep OmniBar expressions, page rendering and the broader role of notebooks in the UI outside the first chat milestone.

The current `AgentChatToolHandler::invoke_classified` checks the tool envelope and requests tool access before parsing the shell expression. Separate pure validation from permission requests so a driver can inspect syntax errors first. Keep authorization checks around preparation that accesses protected state, dispatch and disclosure. The existing `OllamaConversation` loop processes a whole batch before returning control to inference. Expose the individual proposal and review transitions there.

### Acceptance scenarios

Create a headless chat, enqueue “List the Azure DevOps pipelines”, and advance it with `wait`. Open the same chat in egui. Compare the tool calls, authorization decisions, results and actual model inputs. A successful account lookup after a failed pipeline query leaves the failed query in history. If an agent later removes that exchange from context, scrubbing back should show when and why it disappeared.

Suspend a call at output disclosure, exit the waiting CLI with the host still running, then decide from a fresh CLI. Verify one execution, one decision and the expected model-visible result. Repeat with a denial and verify the private result stays local. Separately terminate a host during microphone capture. Verify the conversation reopens with capture cancelled.

Move two queued messages into drafts, edit their attachments in separate invocations, reopen the GUI and switch between them. Finalize them in reverse order. Check the actual inputs against the timeline.

Edit draft B in egui while the CLI edits C. Verify a competing edit of B cannot overwrite the GUI's work. Switch B to watch mode, apply a CLI edit and verify it appears in egui. Attempt an edit based on the earlier revision and verify the conflict is visible.

Pause between two tool calls. Verify the first result is retained, the second waits for resume and the first never runs again. Rewrite A while keeping B and verify B's original request. Fork from a prior revision, edit the parent and verify the child retains its context and backlink. Cancelling a child job must leave the parent's jobs alone.

Create a draft from revision 100. Advance the live chat to revision 115 through tool calls and verify the draft stays unchanged. Replace a lookup with a summary and commit. Verify the active context equals the submitted draft in order and content, with no appended editing exchanges or commit receipt. Inspect revision 115 to recover the intervening calls. Import a replacement with an orphaned tool reply and verify there is no partial commit.

Query a fork by timestamp, remove the last observed message from context and repeat the query. Compare active and draft token estimates. Change each limit independently via CLI, verify egui reflects it and restore inheritance. Confirm historical model requests remain unchanged.

Race a human steer against a proposed rewrite. If the steer arrives first, verify the model sees it and can abandon or resubmit the commit. If the commit wins, verify the steer reaches the new context. Restore an identical context and check that execution counters survive. Retrieve the original human text after an agent rewrites it.

Change the share limit in the first of two tool calls. Check that the second disclosure uses the new setting within available headroom. Run an example monitor across usage readings of 75%, 81%, 85%, 65% and 82%. Expect two attributed notices and no automatic context rewrite.

While an invocation awaits approval, edit the surrounding transcript. Verify the reviewer still sees the exact proposed command and that changing the invocation cannot reuse the decision. Replay the historical exchange and verify zero additional executions.

Assign a chat to a notebook driver. Queue a message that matches a skill. Open egui and verify the message remains pending until the notebook prepares the instructions and advances the chat. Inspect the first model request and the recorded author of each insertion. Repeat with an unrelated message and verify the skill is absent.

Start a notebook from the CLI, close its tab and resolve a pending review from another client. Reopen the tab and verify the same run progressed exactly once. Edit the running cell, restart it explicitly and check that waiting on the old run returns its own outcome. Observe a tab navigation through a window event stream.

Step to a proposed command and replace it before validation. Verify only the replacement reaches review. Stop the assigned driver during review and open egui. Verify no automatic takeover, then explicitly reset the driver and resolve the original pending decision once.

Schedule a background producer, a pause and a cell that cancels the producer. Verify `run-all --wait` stays pending at the pause and returns once the remaining cell and producer have finished. Repeat without the cancellation cell and verify waiting continues until the producer is stopped.

Step through a batch of three calls. Finish the first, then request fresh inference at the second proposal. Check that the first result survives, both remaining calls have superseded replies and neither was dispatched. Count exactly one matching reply per call in the next request.

Run a loop of blocking steps with a slow transition. Confirm the next step cannot start early. At an approval boundary, verify the loop yields once without consuming a permit or spinning. Run the same step in the background and verify another client can read status without triggering another dispatch.

### Open questions

- How should two competing context replacements be ordered?
- How should a second client observe a chat whose notebook driver is active?
- Should polling a fork expose revisions and removals alongside new messages?
- Which pending decisions can survive loss of the host when the underlying data is gone?

## Implementation checklist

**Planning baseline** · `D:/Repos/Azure/Cloud-Terrastodon` · `feature/ctmp` · `f8a777ed`. The worktree also contains separate Entra user changes. Check `git status --short --branch` and preserve unrelated work. Read [AGENTS.md](../AGENTS.md) before editing. Follow the [streaming plan](streaming-implementation-plan.md) for existing job and cancellation behavior. Keep local patches, use the default target, never publish and limit disk recovery to Cargo targets per the owner's 2026-12-14 instruction.

Use [ ] for pending, [~] for started, [x] for verified and [!] for blocked. Record tests, outcomes and outstanding gaps under each item. Start with **1.1**. The first milestone ends at **1.4**. Its proof is a CLI-driven chat visible in egui with an export showing exactly what the model received. The remaining phases extend that working path. Avoid a new `ct shell --chat` mode.

### [x] 1.1 Persist a pending message and reopen it

Verified 2026-12-14. The pending_message_survives_reopen_racing_delivery_and_torn_tail test passed. Separate debug executable invocations created a chat, enqueued a message and read it back with message list, status and list using an isolated profile. Revision 2 had one pending message and no inference.

Trace [agent dispatch](../crates/shell/src/agent_cli.rs), [live IDs](../crates/shell/src/agent_chat_thread_id.rs), [title changes](../crates/shell/src/agent_chat/chat_snapshot.rs) and [notebook storage](../crates/shell/src/notebook_store.rs). Start with a typed create → enqueue → reopen test in an isolated profile. Implement prefixed IDs, versioned events, ordered replay and guarded appends. Expose `agent chat create`, `list`, `show`, `send`, `message list` and `status` through shared CLI and shell registrations. Keep turn execution separate.

**Verify** with two processes. Create and send, exit, then list the same pending message from another process without contacting Ollama. Check a stale concurrent append, a torn final record and an unsupported schema. No previously committed message can disappear or be delivered twice.

### [x] 1.2 Advance one transition through to an approved tool reply

Verified 2026-12-14. Isolated CLI steps and the live diagnostic crossed the execution and disclosure boundaries. The replay test covers a batch of three calls, a stale decision, an agent decision, exclusive ownership, a denied disclosure, an interrupted dispatch and supersession of the other two calls. The focused suite also covers replacing a proposal before validation.

Extract the host-independent state machine from [OllamaConversation](../crates/ollama/src/ollama_conversation.rs), [OllamaPendingTurn](../crates/ollama/src/ollama_pending_turn.rs) and [the shared driver](../crates/shell/src/agent_chat/chat_driver.rs). Implement blocking step, repeated wait, approval yield, pause, cancellation and supersession. Persist pending decisions and bind them to exact invocations. Preserve the distinction between execution permission and output disclosure.

**Verify** the blocking loop and three-call scenarios above through the production execution path. Use typed fixtures for state transitions and existing test boundaries for deterministic inputs. Exercise approval, denial, interrupted dispatch and disclosure without rerunning work. Check the focused Ollama and review tests below.

### [x] 1.3 Share ownership between egui and headless clients

The profile event file is the source of truth for observers. An OS file lock gives one client permission to advance a chat. `wait --follow --no-yield` holds a live shell between turns and across approval waits. Window actions use Vox. Verified both directions with an isolated profile and local Ollama. The CLI-owned turn executed one help call and the egui-owned turn answered without tools. The last model request and full call records from window RPC matched their CLI counterparts for each turn. The headless driver also accepted a message from a fresh client and released its lease on pause. An isolated egui window displayed the response to a notebook-driven inference.

```powershell
$chat = (ct agent chat create --model ornith-1.5:9b --title "Driver example" | ConvertFrom-Json).chat_id
ct agent chat driver start $chat
ct agent chat send $chat "Reply OK without using tools"
ct agent chat wait $chat
ct agent chat status $chat
ct agent chat tool call list $chat
ct agent chat export $chat
ct agent chat pause $chat
```

A persistent headless driver runs the same executable with `wait --follow --no-yield`. The profile event file and the OS lock coordinate independent processes. A pending approval outlives every process. Live variables stay in the owning process. Pausing this headless driver releases the lease and ends that process. Use `resume` and explicitly start a new driver to continue.

Connect [the standalone page](../crates/ui_egui/src/agent_chat/durable_chat.rs) and CLI to one profile-scoped runtime. Use [local window RPC](../crates/shell/src/agent_window.rs) as a reference for Vox connections. Keep window navigation separate from chat operations. Add tool inspection, exact request history and versioned export. Remove the superseded live-thread paths once their callers use the new schema.

**Verify** by creating an isolated headless chat, joining from egui while a CLI owns it, resolving a pending decision and exporting both views. Compare call IDs, results, disclosures and request contents. Check one owner, exactly one execution, and no extra execution after losing an observer. Repeat with the GUI as owner.

#### Copy a conversation or inspect the request

**Copy conversation** includes completed messages and model-visible tool replies in the working context. A pending command and queued messages stay outside the copy. Use **Select messages** for a subset, or **Copy options** for messages alone, full local results, summaries and live shapes. In **Model context**, use the revision slider first. The JSON tab and history export can include private data.

```powershell
ct agent chat transcript $chat
ct agent chat transcript $chat --revision $revision --mode messages
ct agent chat transcript $chat --message $messageId --mode local
ct agent chat transcript $chat --mode summaries
ct agent chat transcript $chat --mode shapes
ct agent chat transcript $chat --revision $revision --request
ct agent chat transcript $chat --request --omit-tools
```

The default mode is `model`. Request JSON uses the last recorded request at or before that revision. It can predate the assistant reply. A missing request produces an error. Use `agent chat export` for the full event log. Agents only receive disclosed result text. Shapes require the process that owns the live values.

Use `agent chat limits show` to inspect the effective allowance. A result that exceeds it yields a notice without any of the result content. Follow the notice in the same shell to inspect the saved shape or request a smaller selection. The number names a result in that chat and can have gaps. The result text survives restart, while the live pipeline value expires.

#### Standalone controls and storage

Open **Agent Chat → Chats** to create a chat or open its title. A chat has its own shell session. Opening a notebook never creates a chat. To let a notebook step a specific chat, assign it with `ct agent chat driver set $chat $notebook`, then run `agent chat step CHAT_ID` in that notebook. Use `ct agent chat driver reset $chat` to release it.

- **Conversation** shows live text, token rates, tool stages, diagnostics and expandable logs. Review a proposed command directly under it. An input-dependent stage can pause again with the concrete arguments. Earlier completed stages stay complete. A disclosure review determines what the model receives.
- **Drafts** lists saved messages, including attachments, and the queue. Edit a draft and save or discard to release its lock. Queue it, reorder queued messages or return one to drafts. Saving a draft does not start inference.
- **Permissions** selects the chat profile. Command defaults can permit read-only action trees for 15 minutes. Reapply the profile without that option to end the grant early. Existing denials still apply. A chat cannot grant itself a new profile.
- **Settings** selects the model, renames the chat or requests a fresh title. A chat named `New chat` gets a separate tool-free title request after its first answer. Explicit titles win over a late suggestion.
- **Model context** uses the selected revision for Rich, JSON and copy. Rich is read-only. **Limits** controls context and disclosure allowances.

```powershell
ct agent chat rename $chat 'Pipeline review'
ct agent chat model $chat $model
ct agent chat permissions $chat --profile built-in:manual --permit-reads
ct agent chat permissions $chat --profile built-in:manual
ct agent window navigate "chat/$chat/permissions"
ct agent window navigate "chat/$chat/context/rich"
```

New events use schema 4. The reader accepts versions 2 and 3 in the same history. Existing records stay intact. New records can capture the chat profile, title, model, elapsed time, output budget and input review checkpoint. Typed tool values and live diagnostics remain in memory. Reopening a saved result displays its recorded text without executing it. Old notebook chat routes open the notebook editor.

### [x] 1.4 Diagnose the Azure DevOps pipeline listing

Verified 2026-12-14 in an authorized personal test project. The model repeated `help azure dev-ops build definition list --help`, which selected global help. Added a regression case for the duplicate help form. After steering, the explicit identity and project query projected 35 rows. The result, model-visible reply and next request agreed byte-for-byte. The model misinterpreted name prefixes as different project scopes. Clarifying the existing project filter produced all 35 names with zero differences against an independent direct listing. The local export is ignored by Git.

Use the rebuilt executable with an authorized test organization and project. Keep the initiating prompt, actual tool calls, first failing stage, decisions, local diagnostics and exact model inputs together. Check explicit organization, project and identity selection, projection validation and token limits. Keep live results out of tracked fixtures.

**Verify** by identifying the first incorrect decision or lost detail, or documenting a successful listing. Distinguish a model error from a host rejection or withheld result. If the environment prevents the live run, record the precise blocker and leave this item open. Finish with the standard build.

### [x] 2.1 Complete the editable conversation and timeline

Tests cover draft revisions, queue permutation, detached replacement, historical replay, steering conflicts and fork backlinks. Local results and model-visible replies are separate. A live CLI exercise moved two queued messages into drafts, attached images in separate invocations, queued them in reverse order, changed one active message via a context draft, and forked the earlier revision. The child retained the original text and its parent link. A separate CLI check applied the measured model maximum and restored inheritance. Use `limits show --draft` to estimate text without counting base64 images. The last inference recorded the model maximum, loaded context, prompt and generated token counts.

`fork create --copy-variable NAME` opts into copying plain values or snapshots from the calling workspace to a child on that same host. Use a separate flag for each name. A stream copy includes a closed job summary in NAME_job. This is an in-memory operation. A different process cannot recover live bindings. Project complex objects into plain values before copying.

Implement message drafts, queue controls, steering, context replacement, history queries, limits and independent forks. Use the decisions above for authorship, session isolation and historical result availability.

**Verify** the edit races, exact replacement, fork isolation and limits scenarios above. Reopening a prior revision must preserve its original request without executing any tool.

### [x] 3.1 Host notebook sessions and expose domain events

Verified notebook scheduling via a running egui host with the chat tab selected. CLI approval checks the source, cell and scheduled run. Window navigation yielded typed events. The host retains notebook execution independently of tab visibility. In a live isolated window, a reviewed `pause` held the following two cells in Queued. `notebook continue` released them and all three completed. After a separate cancellation and restart, `notebook wait --run` reported Cancelled for the old run and Completed for the replacement. Tests cover background work preventing idle, source snapshots, event replay, cancellation, job completion and mod catalogue differences. Notebook memory figures are estimates. The notebook execution host currently requires a running window.

Move [Run all](../crates/ui_egui/src/notebook_run_all.rs) into the shared host. Extend [notebook commands](../crates/shell/src/notebook_cli.rs) with lifecycle, scheduling and run controls. Add typed subscriptions for the Q45 domains.

**Verify** the idle, pause, cancellation, changed source and tab closure scenarios above. Check that each subscription observes an actual domain change and releases its own resources on cancellation.

### [x] 3.2 Demonstrate an editable notebook driver

Verified the editable driver against local Ollama. An unassigned CLI was refused while the notebook owned the chat. The notebook admitted the request and received OK after two cell approvals. All five cells completed and the chat returned to idle. The skill predicate selected the matching branch for a pipeline query and skipped an unrelated term. The subsequent local inference request included the supplied system instruction. The template keeps both trigger and text in editable cells. There is no global skill loader. The native GUI, CLI and notebook each drove an isolated chat to idle.

Ship a basic driver and an optional skill discovery example. Retain the native egui and CLI drivers. Exercise ownership handoff, review suspension and explicit recovery.

**Verify** the same deterministic chat with all three drivers. Compare ordered transitions, execution counts and disclosures, allowing for distinct IDs. Demonstrate that changing a skill notebook can change the next inference without rebuilding CT. Revisit OmniBar composition separately.

### Context monitor example

Under Notebook examples, assign **Context monitor** to a chat. Run the notebook and review the proposed commands. The notebook supplies the thresholds, message text and delivery role. The watcher projects every revision in order, so two crossings within one batch are distinguishable. A missing context size gives an unknown percentage until the user configures one or a model measurement arrives.

```text
agent chat limits watch CHAT_ID --at-least 80 --rearm-below 70
```

In a live pipeline, omit both thresholds to see usage at every revision. Add `--from-revision N` to start with a historical state. A standalone invocation returns the first nonempty batch. The estimated percentage uses the text estimate divided by the requested or loaded context. The last measured inference counters are available separately.

## Verification record, 2026-12-14

- The focused suite passed 42 tests across shell (30), Ollama (6) and egui (6). `cargo build` and `git diff --check` succeeded. The development build reported two existing teamy-vox manifest warnings.
- A CLI replay starting at revision 1 used the same watcher as the monitor. Estimated percentages 75, 81, 85, 65 and 82 emitted only revisions 3 and 6 at 81% and 82%. A separate live chat drove the model from the headless host while another client waited. Pausing released ownership.
- In the personal profile the live test chat reopened at revision 31, idle. All 11 matching built-ins and both voice providers were selected, permitted and active. Keep personal test exports local.
- Verification limits include host loss during real microphone capture, simultaneous human GUI editing while a second client edits a draft, and the full warning template delivering repeated notices under a real workload. The tested cases use simulated interruption, concurrent store clients and replayed context measurements respectively. The tests exercise the three drivers independently, without requiring the model to generate identical replies on independent runs. A pending review of a dynamic or compound cell still requires the notebook UI. The single-expression CLI approval checks the run and exact source.

## Verification commands

Run from the repository root. Inspect tests for service access first. Extend the filters with new behavior tests as each item lands. The earlier window tests alone cannot prove the standalone runtime.

```powershell
cargo test --locked --offline -p cloud_terrastodon_shell -p cloud_terrastodon_ollama -p cloud_terrastodon_ui_egui --lib --message-format short -- agent_chat::chat_ chat_usage_crossings append_only_ndjson_replays_revisions stream_cell_rerun notebook_variable_snapshot notebook_host_ notebook_session_ notebook_run:: notebook_run_ agent_chat::edits:: ollama_conversation::tests:: forced_approval_reviews_the_tool_command_and_result_separately an_invalid_projection_returns_field_names_before_pipeline_approval local_window_rpc_authenticates_and_routes_one_request stream_run_all_ notebook_run_all:: event_watch:: event_watch_ job_watch shell_help_lists_and_describes_only_available_operations window_event mod_event
git diff --check
cargo build
```

## Earlier window-control verification

```powershell
cargo test --locked --offline --message-format short -p cloud_terrastodon_ui_egui -p cloud_terrastodon_ollama -p cloud_terrastodon_shell --lib -- agent_chat_ui_tests:: agent_chat_tool_logs:: notebook_cell_logs:: chat_resource_breadcrumbs an_invalid_projection_returns_field_names_before_pipeline_approval ollama_conversation::tests:: mods_page_ portal_workspace:: chat_parity chat_profile_checks agent_window:: agent_repo:: ollama_context:: agent_shell_command::tests:: window_capture:: cli_proposals_and_reviews prompt_commands_use shell_rule_test_checks
cargo build --locked --offline
```

After building, check that navigation preserves the original tab, the crop matches the requested rectangle, and the clipboard receives a test transcript. Use an empty local test profile and synthetic chat data.
