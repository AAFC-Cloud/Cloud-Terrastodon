# Authorization Engine v2 Specification (Phase 2.1)

**Status:** Locked design spec (grilled + multi-model preflight audited by GPT 6.3 Astra, SubQ Savant 1.4, and Claude Haiku 5.5 on 2026-12-16)  
**Working branch:** `feature/ctmp`  
**Parent roadmap:** [feature-ctmp-stabilization-and-redesign.md](feature-ctmp-stabilization-and-redesign.md)  
**Predecessor:** [shell-operation-authorization.md](shell-operation-authorization.md)

---

## 1. Purpose and locked design decisions

Authorization Engine v2 unifies command policy, resource capability ownership, pipeline-input inspection, value provenance, zero-trust payload withholding, and typed review drafting onto one Facet-reflected surface, hardened against every P0/P1 finding from the multi-model preflight audit:

1. **Zero hardcoded "human-only" CLI paths + four structural runtime mechanics:**
   - Every capability—including responding to pending approvals (`review respond`), delegating permissions, pre-flighting authorization bounds (`safety preflight`), and explicitly requesting disclosure (`disclose`)—has a first-class CLI surface usable by humans and explicitly authorized reviewer/supervisor agents.
   - Programmable `ShellRuleExpression` rules and `OperationAuthorizationDecisionLog` grants make all command and resource-ownership policy decisions, backed by **four non-bypassable structural runtime mechanics** ("the physics"):
     1. **Conjunctive deny-dominant admission:** Execution requires `(command permitted) AND (every referenced resource permitted) AND (zero Deny from any rule or decision-log entry)`. An abstained resource rule becomes `Ask`—a generic command permit (such as `built-in:read-only-core`) can never satisfy an unauthorized resource.
     2. **Authenticated `CallerPrincipal` + anti-self-approval + monotonic delegation:** `CallerPrincipal` is authenticated by the host end-to-end across shell, notebooks, GUI, Vox RPC (`notebook run-all`, `OperationPage`), and providers (fixing live confused-deputy escalations to `ExecutionOrigin::User`). A non-human principal cannot approve a pending review whose `target_caller == caller`, and delegated grants are monotonically bounded by the delegator's own delegatable authority.
     3. **Handle & revocation physics:** Unforgeable handle lookup (`NotFound` on unknown ID), monotonic attenuation (`attenuated.rights ⊆ parent.rights`), physical teardown on revocation (`LiveHandle` closes its OS resource / signals playback supervisor; `PermitRevoked` permanently retires that `permit_id`), and transactional/atomic multi-grant reservation + idempotent review persistence.
     4. **Fail-closed active baseline rules on upgrade:** Mandatory baseline rules (anti-self-approval, owner-scope, revoked-resource deny, `Hidden` non-interference) activate automatically on upgrade rather than entering `DisabledAwaitingReview` (`agent_rule_catalog.rs:106-137`); if mandatory baseline rules fail to load or validate, agent execution fails closed. Existing Rust guards remain in place until differential parity tests prove zero regressions.
2. **Typed `CallerPrincipal` + additive `ExpressionSurface`:**
   - Add `CallerPrincipal` (`Human`, `AgentChat { chat_id }`, `NotebookCell { notebook_id, cell_id, origin, chat_id }`) on `OperationAuthorizationDecisionRequest` and expose `CloudTerrastodonExecutor::caller()`.
   - Add `#[facet(default)] pub surface: Option<ExpressionSurface>` (`Omnibar`, `NotebookCell`, `AgentChat`, `Chrome`, `NavEntry`, `TerminalCli`) on `OperationAuthorizationScopeContext` (single owner: Track 2 Slice 2).
   - Preserving initiating authority: when an agent launches a notebook (`notebook run-all` / `notebook cell run`), its cells execute under the initiating `AgentChat` principal (never escalating to `Human`), unless an explicit, auditable human-approved delegation is attached.
3. **Hybrid capability model (Cap'n Proto Level 1 + Level 2) with owning leases vs. historical receipts:**
   - *Level 1 (ephemeral):* Unforgeable live handles (`LiveFileHandle`, `ShellStreamHandle`, `LivePlaybackHandle`) implement a shared `LiveHandle` trait, carry a typed `LiveHandleId`, and register `Weak` metadata entries in `LiveHandleRegistry`. **`CliOutput` distinguishes owning handle leases from non-owning historical receipts**: `ShellToolResults` and audit receipts never clone an owning OS-handle `Arc`, ensuring deterministic close-on-unset / close-on-scope-pop.
   - *Level 2 (durable):* Persisted resources (`ChatDraft`, `ChatContextDraft`, chats, notebooks) record immutable `created_by: CallerPrincipal` separately from `last_edited_by` (fixing the fact that `ChatDraft` currently stores author only inside `ChatMessage.author` and `agent_chat_context_edit_cli.rs:84-95` overwrites `author` on edit). Secondary file-read paths (`agent_chat_draft_edit_cli.rs:53-76`, `agent_chat_context_import_cli.rs:26-56`) route through the same file authorization boundary.
4. **Structured `pipeline_input` + `argument_provenance` on `OperationAuthorizationDecisionRequest`:**
   - Every stage receiving piped data attaches `PipelineInputAuthorization` (shape, bounded canonical value/summary when non-hidden, optional `bound_field`, handle `ResourceDescriptor`, `ValueProvenance`).
   - Suspended pipeline approvals (`chat_binding.rs:13-20`) and stream batches (`shell_stream.rs:54-84`) preserve typed provenance and handle generation instead of flattening to `Vec<String>` / untagged `Value`. Live bindings expire cleanly across host restarts.
   - **Audit-log hygiene:** `decision-log.ndjson` never persists plaintext `Hidden` payloads—only redacted digests, shapes, and provenance descriptors.
5. **Hybrid `ValueProvenance` + practical payload withholding with predicate-oracle guard + explicit `disclose`:**
   - `CliOutput` retains zero-copy concrete `Arc<dyn CliOutputValue>` storage with an O(1) value-level `ValueProvenance` sidecar + sparse `BTreeMap<FieldProvenancePath, ValueProvenance>` overlay for composite transforms (`select`, `extend`, `map`).
   - **Strictly monotonic disclosure ceiling:** An enclosing `Hidden` policy can never be lowered by a field override or downstream transform (`select`, `where`, `map`, `extend`, `var set`, row splat).
   - **Predicate-oracle guard:** `shape` (schema metadata) is always inspectable on `Hidden` values; `count` is automatically visible **only** on unfiltered, non-predicate-derived hidden collections (`predicate_tainted == false`). Filtering via `where` / `find` marks the resulting collection's cardinality `predicate_tainted = true` (requiring explicit `disclose` / approval before `count` is revealed), eliminating the 1-bit binary-search oracle (`$secret | where $_.x >= "m" | count`). Timing and existence side channels are explicitly documented as out of scope.
   - **Explicit `disclose` & `safety preflight` commands:** Agents can call `safety preflight <expr>` (read-only inspect, zero prompts/side effects) to discover their bounds, run `$hidden | select name | disclose` to request explicit declassification of a specific authenticated projection, or embed `[[tool-result:#N]]` (bound to chat ID, tool call ID, and transcript revision) as an inert human-only view in assistant Markdown.
6. **Narrow read-only provenance API in `teamy-figue`:**
   - Export `figue::provenance::{ConfigFile, Provenance}` and read-only `DriverOutput::merged_config(&self)` / `DriverOutput::field_provenance(&self)` on the local `feat/teamy/positional-enum-help` branch before cutting `6.0.0-rc.11`.
7. **Upgraded `ShellRuleExpression` + honest `ask_by_default` bridge + additive `decision-log.ndjson` compatibility:**
   - Expose `$request.canonical_arguments` with transparent `value` unwrap AND a canonical `$request.arguments` alias (updated alongside `ShellRuleExpression`'s static validator at `shell_rule_expression.rs:260-350`), typed presence checks (distinguishing missing identity / malformed paths / legitimate `null`), and dynamic `$request` comparisons.
   - Keep existing `ask_by_default` declarations across ~200 command macro sites (`crates/registry`, `crates/app`, CLI crates) functioning as a default-rule generator rather than claiming a shell-only removal.
   - Reuse existing `OperationAuthorizationDecisionLogEntry::PermitRevoked` (`operation_authorization_decision_log_entry.rs:20`) — do not add a duplicate `RevokePermit` variant.
8. **Unified typed `ReviewResponseDraft` across Agent Chat AND Notebook cells:**
   - Unify both Agent Chat and Notebook cell approvals (`notebook_cell.rs`, `notebook_cell_approval.rs`, retiring raw `{arguments:#?}` and `PermitDraft::for_cell`'s 1-use default) onto `ReviewResponseDraft` (`Permit` vs. `Deny` with validation table, `OptionalJiffSpanProxy` + fieldwise `PartialEq`, preserved form values when toggling Permit ↔ Deny, and a `One call` preset defaulting to `ShareAutomatically` for non-hidden outputs).
   - Move residual synchronous `evaluate_sync` (`notebook_cell.rs:752-755`) off the egui render thread, and make review grant persistence + chat event publication (`durable_review.rs:205-238`) idempotent via a review transaction ID.

---

## 2. Crate boundaries and domain types

All production types follow [AGENTS.md](../../AGENTS.md): one type per file, Facet-only, `#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]` on wire/persisted structs, and `register_thing!` on reflected contracts.

### 2.1 Crate dependency placement (zero cycles)

| Crate | Responsibilities |
| --- | --- |
| `teamy-figue` (local fork) | Export `Provenance`, `ConfigFile`, `DriverOutput::merged_config(&self)`, and `DriverOutput::field_provenance(&self)`. |
| `cloud_terrastodon_execution` | `CallerPrincipal`, `ExpressionSurface`, `ValueProvenance`, `ProvenanceSource`, `DisclosurePolicy`, `FieldProvenancePath`, `ResourceKind`, `ResourceCapabilityRight`, `ResourceDescriptor`, `LiveHandleId`, `LiveHandle`, `LiveHandleRegistry`, `PipelineInputAuthorization`, `PipelineInputMatch`, upgraded `OperationAuthorizationDecisionRequest`, `OperationAuthorizationArgumentMatch`, `OperationAuthorizationPermitDetails`, `ReviewResponseDraft`, `PermitResponseDraft`, `DenyResponseDraft`, `OutputDisclosureChoice`, `DenyContinuationMode`. Stays `figue`-free. |
| `cloud_terrastodon_app` | Attach `provenance: ValueProvenance` and owning-lease vs. historical-receipt separation to `CliOutput`; bridge `figue::Provenance` into `ProvenanceSource` at CLI parse time. |
| `cloud_terrastodon_shell` | Upgrade `ShellRuleExpression` & static validator (`$request.arguments` alias, typed presence checks, dynamic comparisons, `RulePhase::Disclosure` + `declassify`); conjunctive deny-dominant `ShellRuleEngine` + fail-closed mandatory baselines; `disclose`, `hide`, `safety preflight`, `review respond` CLIs; immutable `created_by: CallerPrincipal` on `ChatDraft`/`ChatContextDraft`; provenance propagation across `select`/`where`/`map`/`extend`/`from json`/`var`/`chat_binding`/`shell_stream`; fix `notebook run-all` caller identity propagation. |
| `cloud_terrastodon_ui_egui` | Shared typed `ReviewResponseDraft` UI for Agent Chat + Notebook cells (with `One call` and a single `Submit` button); idempotent review persistence; move `notebook_cell.rs:752` `evaluate_sync` off render thread; render inert human-only `[[tool-result:#N]]` embeds bound to `(chat_id, tool_call_id, revision)`; fix `OperationPage::execute` synthetic human permit; expose handle/grant revocation in Permissions UI. |

---

### 2.2 Core execution types (`cloud_terrastodon_execution`)

#### `CallerPrincipal` and `ExpressionSurface`
```rust
#[derive(Debug, Clone, PartialEq, Eq, Hash, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum CallerPrincipal {
    Human,
    AgentChat { chat_id: String },
    NotebookCell {
        notebook_id: String,
        cell_id: String,
        origin: ExecutionOrigin,
        #[facet(default)]
        chat_id: Option<String>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum ExpressionSurface {
    Omnibar,
    NotebookCell,
    AgentChat,
    Chrome,
    NavEntry,
    TerminalCli,
}
```
- `OperationAuthorizationDecisionRequest::effective_caller(&self) -> CallerPrincipal`:
  - Returns `self.caller.clone()` when present.
  - Legacy v1 fallback: if `origin == User`, returns `NotebookCell { origin: User, .. }` when both `notebook_id` and `cell_id` exist, else `Human`; if `origin == Agent`, returns `AgentChat { chat_id }` when `thread_id` exists, else fails closed to an anonymous unprivileged agent principal that cannot satisfy any owner-scope rule.
- `CloudTerrastodonExecutor::caller(&self) -> &CallerPrincipal` becomes the single authenticated source propagated into every nested call, Vox RPC (`NotebookHostRequest`), and provider dispatch.

#### Hybrid `ValueProvenance` (`FieldProvenancePath` + predicate-oracle guard)
```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum DisclosurePolicy {
    #[default]
    ModelVisible,
    Hidden,
}

/// Canonical dot-delimited field path validated against empty segments.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Facet)]
#[facet(proxy = String)]
pub struct FieldProvenancePath(String);

#[derive(Debug, Clone, Default, PartialEq, Eq, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct ValueProvenance {
    #[facet(default)]
    pub sources: Vec<ProvenanceSource>,
    /// Monotonic enclosing disclosure ceiling (`Hidden` dominates `ModelVisible`).
    /// No child field override in `fields` can ever yield a lower disclosure than this ceiling.
    #[facet(default)]
    pub disclosure: DisclosurePolicy,
    /// True once collection membership was filtered by `where` / `find` on a `Hidden` value.
    /// Prevents `count` from auto-declassifying cardinality as a 1-bit predicate oracle.
    #[facet(default)]
    pub predicate_tainted: bool,
    /// Sparse per-field provenance overrides for composite transforms (`select`/`extend`/`map`).
    #[facet(default)]
    pub fields: BTreeMap<FieldProvenancePath, ValueProvenance>,
}
```
- **Monotonic effective disclosure rule:** `effective_disclosure(path) = max(self.disclosure, self.fields.get(path).map_or(ModelVisible, |f| f.disclosure))`.
- **Authenticated declassification:** Only an explicit `disclose` invocation (auto-permitted by a matching `RulePhase::Disclosure` rule bound to authenticated source type + lineage + exact field path, or approved via `review respond`) lowers `disclosure` on the resulting output.

#### Unified `LiveHandle`, `LiveHandleId`, and `ResourceDescriptor`
```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum ResourceKind {
    LiveFileHandle,
    LiveStreamHandle,
    LivePlaybackHandle,
    Chat,
    ChatDraft,
    ChatContextDraft,
    Notebook,
    NotebookCell,
    PendingReview,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Facet)]
#[facet(transparent)]
pub struct LiveHandleId(pub Uuid);

/// Shared host contract implemented by `LiveFileHandle`, `ShellStreamHandle`, and `LivePlaybackHandle`.
/// `CliOutput` separates owning leases from non-owning historical receipts so `ShellToolResults`
/// never extends OS file-descriptor or stream lifetimes.
pub trait LiveHandle: Send + Sync + 'static {
    fn handle_id(&self) -> LiveHandleId;
    fn descriptor(&self) -> ResourceDescriptor;
    fn revoke(&self);
    fn receipt_summary(&self) -> String;
}

#[derive(Debug, Clone, PartialEq, Eq, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct ResourceDescriptor {
    pub kind: ResourceKind,
    pub id: String,
    pub owner: CallerPrincipal,
    #[facet(default)]
    pub live_handle_id: Option<LiveHandleId>,
    #[facet(default)]
    pub generation: u64,
    #[facet(default)]
    pub rights: Vec<ResourceCapabilityRight>,
    #[facet(default)]
    pub required_rights: Vec<ResourceCapabilityRight>,
    #[facet(default)]
    pub revoked: bool,
    #[facet(default)]
    pub label: Option<String>,
}
```
- `LiveHandleRegistry` holds **`Weak<dyn LiveHandle>`** entries + generation/revocation state so dropping the last owning variable/scope binding closes the resource deterministically while revocation immediately triggers `handle.revoke()` and invalidates any generation-bound lease.

#### Conjunctive permit predicates & `ReviewResponseDraft`
- `OperationAuthorizationArgumentMatch::matches` upgrades to `matches(&self, request: &OperationAuthorizationDecisionRequest) -> bool`, adding `CallerRelative { reviewed, caller_bound_fields }`.
- `OperationAuthorizationPermitDetails` adds conjunctive `#[facet(default)] pub pipeline_match: Option<PipelineInputMatch>` and `#[facet(default)] pub resource_grants: Vec<ResourceCapabilityGrant>` (so a permit can simultaneously constrain exact arguments AND pipeline shape AND specific resource capabilities!) and updates its manual `PartialEq`.
- `ReviewResponseDraft` (`Permit(PermitResponseDraft)` vs. `Deny(DenyResponseDraft)`) uses `#[facet(default, opaque, proxy = OptionalJiffSpanProxy)] pub grant_timespan: Option<Span>` with fieldwise `PartialEq` (matching `OperationAuthorizationPermitDetails`). Converting `PermitResponseDraft` → `OperationAuthorizationPermitDetails` takes `(&self, request: &OperationAuthorizationDecisionRequest, now: Timestamp)` — sourcing `operation = request.operation.clone()`, `permit_id = Uuid::new_v4()`, `granted_at = now`, and `approved_subspace_snapshot = request.subspace_snapshot.clone().ok_or_else(|| eyre!(...))?` (or validating an explicit leaf fallback for operations without subspace snapshots).
- **UI ergonomics & validation table:**
  - `Scope = ToolCall / CellRun` rejects `grant_timespan` / `max_uses > 1` (disabled/cleared automatically in the draft editor).
  - Toggling Permit ↔ Deny preserves drafted fields in memory so users never lose form work.
  - **One call** binds a single use to the waiting `Attempt` ID, caller and reviewed arguments. Detached requests without an attempt ID retain the legacy `ToolCall` or `CellRun` scope. Hidden outputs default to `KeepHiddenFromModel`. **Submit** applies the active draft. An authorized reviewer can separately save a denial matching selected canonical arguments across future agent calls.

---

## 3. Explicit state machines

### 3.1 Conjunctive deny-dominant admission & disclosure lifecycle

```mermaid
stateDiagram-v2
    [*] --> Prepared: Parse stage + Figue provenance + CallerPrincipal + ExpressionSurface
    Prepared --> ResourceResolved: Resolve LiveHandle leases & durable ResourceDescriptors (fail if handle ID missing)
    ResourceResolved --> MandatoryCheck: Verify mandatory baseline rules loaded & handle/revocation physics intact
    MandatoryCheck --> Denied: Mandatory baseline missing/corrupt OR revoked resource OR self-approval attempted

    MandatoryCheck --> AdmissionEvaluating: Evaluate ShellRuleEngine + decision-log.ndjson
    AdmissionEvaluating --> Denied: ANY rule or decision-log entry returns Deny (deny dominates)
    AdmissionEvaluating --> CheckingConjunction: No Deny
    CheckingConjunction --> Permitted: Command permitted AND every referenced resource permitted
    CheckingConjunction --> AwaitingReview: Command or any resource abstained (never falls through to generic permit)

    AwaitingReview --> DraftingResponse: Human or authorized reviewer agent uses ReviewResponseDraft / review respond
    DraftingResponse --> Denied: Submit(Deny) -> idempotent review tx (decision-log + chat event)
    DraftingResponse --> Permitted: Submit(Permit) -> idempotent review tx (decision-log + chat event)
    AwaitingReview --> Cancelled: CancellationScope triggered

    Permitted --> Executing: Transactional permit charge + generation-bound lease check
    Executing --> Cancelled: Cancelled during execution
    Executing --> Failed: Operation returned error
    Executing --> OutputProduced: CliOutput (owning lease or value) + monotonic ValueProvenance

    OutputProduced --> DisclosureEvaluating: Check ValueProvenance.disclosure & predicate_tainted
    DisclosureEvaluating --> ModelVisible: ModelVisible & within token budget (or explicit `disclose` permitted)
    DisclosureEvaluating --> MetadataOnly: Hidden -> `shape` visible; `count` visible ONLY if !predicate_tainted
    DisclosureEvaluating --> WithheldForModel: Hidden / KeepHiddenFromModel / oversized (audit log stores digest only)
    DisclosureEvaluating --> AwaitingDisclosureReview: Reviewer chose ReviewOutputFirst

    AwaitingDisclosureReview --> ModelVisible: Reviewer approves disclosure
    AwaitingDisclosureReview --> WithheldForModel: Reviewer withholds
    AwaitingDisclosureReview --> Cancelled: Cancelled while awaiting review

    WithheldForModel --> HumanEmbedded: Assistant emits [[tool-result:#N]] (inert human-only render bound to chat+call+rev)
    ModelVisible --> [*]
    MetadataOnly --> [*]
    HumanEmbedded --> [*]
    Denied --> [*]
    Failed --> [*]
    Cancelled --> [*]
```

### 3.2 Level 1 owning lease vs. historical receipt & revocation lifecycle

```mermaid
stateDiagram-v2
    [*] --> Minted: Creator runs open / start-stream / start-playback
    Minted --> ActiveLease: Register Weak entry in LiveHandleRegistry(owner, rights, generation=G)

    ActiveLease --> AttenuatedLease: Derive subset view (child.rights ⊆ parent.rights, shared generation & revoked flag)
    ActiveLease --> ReceiptSnapshot: Store in ShellToolResults / audit log (non-owning summary receipt; no OS handle Arc)
    ActiveLease --> CrossPrincipalGranted: Reviewer submits Permit with ResourceCapabilityGrant (monotonic delegation)

    CrossPrincipalGranted --> ActiveLease: PermitRevoked appended to decision-log.ndjson
    ActiveLease --> Revoked: Revoke triggered -> flip revoked=true, bump generation, close OS file / signal playback supervisor
    AttenuatedLease --> Revoked: Root revoked (all views invalidated immediately)
    ActiveLease --> ClosedOnDrop: Last owning lease dropped (var unset / scope pop / expr end) -> OS resource closed deterministically

    Revoked --> [*]
    ClosedOnDrop --> [*]
```

---

### 3.3 Shell admission and notebook reviews

Each policy implements a noninteractive `preview` and a consuming `evaluate`.
By default `inspect` calls `preview`. Interactive policies can suspend during
inspection to collect a review before dispatch. Neither inspection nor
preflight spends a grant.

The publisher gives the display host a `PublishedStream`. A workspace value
can identify that stream, but only a successful admission can create a
`StreamSubscription` for a shell consumer. Admission checks the producer,
generation and rights, spends the grant and links the job to revocation
before replaying the first row. A read needed to bind a later operation
grants only the read. The consumer must still pass its own check once its
arguments are concrete.

Preflight and execution share the stream consumption plan. An implicit
drain that supplies a branch retains the producer receipt. Preflight joins
the possible branch producers and marks row-dependent checks as deferred.
Job queries bind their full target set before review and use that same
set to return results.

`ShellRuleEngine` combines contributions for a concrete request. A denial
vetoes it. An explicit `require-review` requires a fresh, reviewed answer
for this attempt, even when a reusable grant matches. A permit must cover
the operation and all required rights. Abstention allows the applicable
profile default. Old empty rule branches still abstain. A deferred operand
needs another check after binding. Missing rights, stale snapshots and
evaluation failures cannot become automatic permits.

`Fields` matches the intersection of selected canonical argument paths.
Absence differs from a present null value. Hidden arguments require a
pinned, redacted match. A grant's scope, time window, remaining uses,
action snapshot, argument match, pipeline constraints and resource rights
apply together. Admission considers eligible logged grants newest first in
append order. It stops when covered, charges each selected permit ID once
and rejects an incomplete set without spending it. Independent decision
logs cannot jointly fund one admission.

`ReviewSubmission` checks the host's reviewer and combines the answers.
Any denial suppresses permits in that batch. Stop takes precedence over
Continue. The chat journal checks the waiting revision. A notebook returns
the result to its waiting job. Only an explicit edit changes agent rules.
Running jobs check policy again after review and at each new admission.
An operation already admitted keeps its existing cancellation contract.

### 3.4 Restricted resource group results (deferred prototype)

An opt-in inventory query prototype (`SubscriptionQuery` / `SubscriptionRelease`,
removed from `feature/ctmp` in `2da72bd2` and recoverable from Git history for
Phase C) explored checking read authority separately from row visibility by
compiling a direct comparison on the original typed subscription ID and keeping
the broad result private. Ordinary shell output, exports and persisted histories
have no implicit row policy. See the
[historical design notes](shell-planning-and-authorization.md#step-6b-enforce-release-to-each-recipient).

---

## 4. Schema evolution and backward compatibility

The indexed structured-rule prototype (`StructuredRuleIndex`) was likewise
removed from `feature/ctmp` in `2da72bd2` (recoverable from Git history for
Phase C). Active catalogues retain expressions, revisions and legacy notes. New
log writers group a review's durable responses into `ReviewSubmitted` and the
permits charged together into `PermitsUsed`. Replay also accepts existing single
events. One-call denials replay as `CallDenied` evidence only. A transient
notebook answer stays in memory. Replaying a transaction cannot replenish a
spent grant. A chat retry after an interrupted notification must use the same
call and revision. A separate explicit policy edit may already be visible
if log publication fails. Retry the same edit and review, then refresh
the policy before dispatch.

Keep a consistent backup of the catalogue, decision log and chat journals
before upgrading. Older readers can lack the new event, scope and matcher
variants. Stop writers before downgrading. Use the backup only if no new
decisions or uses were recorded. Otherwise keep the upgraded reader until
a verified conversion preserves denials, revocations, use counts, attempt
bindings and transaction IDs. An older incomplete suspended binding needs
fresh review. Never truncate the log to make it readable by an older build.

- Reuse existing `OperationAuthorizationDecisionLogEntry::PermitRevoked` (`operation_authorization_decision_log_entry.rs:20`).
- Every new field on `OperationAuthorizationDecisionRequest`, `OperationAuthorizationScopeContext`, `OperationAuthorizationPermitDetails`, `ChatDraft`, and `ChatContextDraft` carries `#[facet(default)]`.
- `ChatDraft` / `ChatContextDraft` add immutable `#[facet(default)] pub created_by: Option<CallerPrincipal>` and `#[facet(default)] pub last_edited_by: Option<CallerPrincipal>`. Legacy records recover `created_by` from creation events where unambiguous and fail closed into `Ask` when historical ownership is ambiguous.
- `decision-log.ndjson` redacts any `Hidden` `PipelineInputAuthorization.canonical_value` and hidden argument values to deterministic SHA-256 digests + shapes before writing to disk.

---

## 5. Verification gates (aligned with Track 2's 7-slice master order)

- `../figue`: `cargo clippy --all-targets -- -D warnings` and `cargo test --all-features -- --test-threads=1`.
- Behavioral differential & security gates:
  - Differential parity tests proving zero previously forbidden operations become implicitly authorized before removing any legacy Rust guard.
  - Two executions differing only in `Hidden` payload verify model-visible transcripts, `where | count` (predicate-tainted), diagnostics, and `decision-log.ndjson` stay indistinguishable except for explicitly `disclose`d projections.
  - Anti-self-approval test: Agent A cannot run `review respond` on its own pending request; authorized Supervisor Agent B can approve within B's delegatable authority and cannot escalate beyond it.
  - Confused-deputy test: `notebook run-all` triggered by an agent executes every cell with `AgentChat` authority, never `Human`; `OperationPage` cannot manufacture synthetic human permits.
  - Revocation race & crash recovery tests: revocation between inspection/approval/use fails closed; crash between grant log append and chat review event recovers idempotently.
  - Headless multi-frame egui tests for unified `ReviewResponseDraft` across both Agent Chat and Notebook cells with zero synchronous render-thread disk I/O (`notebook_cell.rs:752` fixed).
- Final gate: `./check-all.ps1` exits 0 cleanly.
