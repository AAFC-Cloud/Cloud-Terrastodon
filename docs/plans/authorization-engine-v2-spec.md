# Authorization Engine v2 Specification (Phase 2.1)

**Status:** Approved design spec (grill complete 2026-12-16; ready for implementation)  
**Working branch:** `feature/ctmp`  
**Parent roadmap:** [feature-ctmp-stabilization-and-redesign.md](feature-ctmp-stabilization-and-redesign.md)  
**Predecessor:** [shell-operation-authorization.md](shell-operation-authorization.md)

---

## 1. Purpose and confirmed design decisions

Authorization Engine v2 unifies command policy, resource capability ownership, pipeline-input inspection, value provenance, zero-trust disclosure, and typed review drafting onto one coherent, Facet-reflected surface. Every decision below was confirmed during the Phase 2.1 grill:

1. **Typed caller identity + caller-relative predicates:** Add a typed `CallerPrincipal` to `OperationAuthorizationDecisionRequest` and support caller-relative comparisons in both `ShellRuleExpression` and `OperationAuthorizationArgumentMatch` (so both built-in rules and saved permits can match targets against the active caller).
2. **Hybrid capability model (Cap'n Proto Level 1 + Level 2):**
   - *Ephemeral session resources* (opened file handles, background `ShellStreamHandle`s, attenuated handle views) use unforgeable live handles carried in `CliOutput` / `ShellVariables` and tracked in a host-owned `LiveHandleRegistry`.
   - *Durable persisted resources* (`ChatDraft`, `ChatContextDraft`, chats, notebooks) record factual `owner: CallerPrincipal` metadata (replacing `author: ExecutionOrigin`) and revocation state.
3. **Single policy engine (`ShellRuleExpression` + `OperationAuthorizationDecisionLog`):** Command policy, resource ownership, cross-principal transfers, and attenuation are evaluated entirely through `ShellRuleExpression` rules and recorded grants—no hidden Rust ACL gate or `ask_by_default` special-case flags duplicating policy behind the rule engine's back. Data-layer lookups only enforce existence/unforgeability (forging a non-existent handle ID fails as `NotFound`, not as a hidden policy).
4. **Creator-owned by default with explicit attenuation, transfer, and immediate revocation:** Resources belong to their creator (`owner == caller`). Passing a resource across principals requires a human-approved grant or attenuated handle view. Revoking a live handle or durable grant takes effect immediately and fails closed on subsequent invocations.
5. **Structured `pipeline_input` on `OperationAuthorizationDecisionRequest`:** Every stage receiving piped data attaches a structured `PipelineInputAuthorization` (shape, canonical summary/value, optional bound target field, handle descriptor, provenance) so rules evaluate both `bind_pipeline_input` commands and direct `CliOutput` sinks (`var set`, `as`, `hide`, `read`) without flattening handles or values through CLI strings.
6. **Hybrid `ValueProvenance` on `CliOutput`:** Keep zero-copy concrete `Arc<dyn CliOutputValue>` storage on `CliOutput`. Attach an O(1) value-level `ValueProvenance` sidecar (default origin + `DisclosurePolicy`) plus a sparse `BTreeMap<FieldProvenancePath, ValueProvenance>` overlay populated only by composite transforms (`select`, `extend`, `map`), with conservative taint union on joins/interpolations.
7. **Strict non-interference + field-level declassification + human-embedded hidden results:** `Hidden` disclosure propagates through all downstream transforms (`select`, `map`, `var set`, interpolated args) and blocks model viewing unless a human explicitly approves disclosure or a rule explicitly declassifies a projection (e.g. `shape`, `count`, or named safe fields). Assistant responses can embed hidden tool results for human rendering (e.g. `[[tool-result:#N]]`) without exposing their contents to the model.
8. **Narrow read-only provenance API in `teamy-figue`:** Expose `figue::provenance::{ConfigFile, Provenance}` and read-only provenance accessors on `DriverOutput<T>` on the local `feat/teamy/positional-enum-help` branch before cutting `6.0.0-rc.11`, feeding CLI/env/file/default origins into `OperationAuthorizationDecisionRequest`.
9. **Upgraded `ShellRuleExpression` + additive `decision-log.ndjson` compatibility:** Add optional-tolerant field navigation, dynamic `$request` comparisons, and structured `$request.caller` / `$request.arguments` / `$request.pipeline_input` / `$request.resources` access while keeping existing v1 `decision-log.ndjson` records deserializable via additive `#[facet(default)]` fields.
10. **Typed `ReviewResponseDraft` with unrepresentable invalid states:** Model the review card as drafting a strongly typed `OperationAuthorizationDecisionResponse` (`Permit` vs. `Deny` top-level enum with mutually consistent subfields) plus one `Submit` action, with optional 1-click preset buttons that populate and submit valid variants instead of exposing contradictory dropdown/button permutations.

### Explicit non-goals for Phase 2.1
- Do **not** implement Phase 2.2 shell commands (`open`, `read`, polymorphic `substring`, `repo`, `tutor`) beyond the handle/capability traits and `hide` / disclosure seam they plug into.
- Do **not** publish `teamy-figue 6.0.0-rc.11` yet; keep the local `[patch.crates-io]` override until Phase 2.1–2.2 settle.
- Do **not** add live Azure/Azure DevOps network calls in tests; all verification stays offline with synthetic fixtures.

---

## 2. Crate boundaries and domain types

All production types follow [AGENTS.md](../../AGENTS.md): one type per file, public fields unless an invariant requires private storage, Facet reflection only (zero `serde`/`chrono`), `#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]` on wire/persisted structs where appropriate, and `register_thing!` on reflected contracts.

### 2.1 Crate dependency placement (zero new cycles)

| Crate | Responsibilities added in Phase 2.1 |
| --- | --- |
| `teamy-figue` (local fork) | Export `Provenance`, `ConfigFile`, `DriverOutput::merged_config(&self)`, and `DriverOutput::field_provenance(&self)` (read-only). |
| `cloud_terrastodon_execution` | `CallerPrincipal`, `ValueProvenance`, `ProvenanceSource`, `DisclosurePolicy`, `FieldProvenancePath`, `ResourceKind`, `ResourceCapabilityRight`, `ResourceDescriptor`, `LiveHandleId`, `LiveHandleRegistry`, `PipelineInputAuthorization`, upgraded `OperationAuthorizationDecisionRequest`, `OperationAuthorizationArgumentMatch`, `OperationAuthorizationPermitDetails`, `OperationAuthorizationDecisionResponse`, `ReviewResponseDraft`, `DisclosureVerdict`. Stays `figue`-free. |
| `cloud_terrastodon_app` | Attach `provenance: ValueProvenance` to `CliOutput` (`clone_value`, `view_facet`, `project_facet*` preserve/extend provenance); bridge `figue::provenance::Provenance` into `ProvenanceSource` at CLI argument parsing. |
| `cloud_terrastodon_shell` | Upgrade `ShellRuleExpression` (optional-tolerant navigation, dynamic `$request` comparisons, `declassify` / `disclosure` verdicts); replace hardcoded `ask_by_default` and `chat_id == caller_thread_id` checks with built-in v2 rules; populate `OperationAuthorizationDecisionRequest.{caller, pipeline_input, resources, argument_provenance}`; add `hide` command; record `owner: CallerPrincipal` on `ChatDraft` / `ChatContextDraft`; propagate `ValueProvenance` across `select`, `where`, `map`, `extend`, `from json`, `var`, and row bindings; enforce disclosure & declassification in `ChatDriver`. |
| `cloud_terrastodon_ui_egui` | Replace contradictory review buttons/dropdowns with typed `ReviewResponseDraft` editor + `Submit` + valid 1-click presets; render human-visible `[[tool-result:#N]]` references in assistant Markdown while preserving model-withheld badges; display live handles and revocable grants in Permissions UI. |

---

### 2.2 Caller principal (`cloud_terrastodon_execution`)

```rust
#[derive(Debug, Clone, PartialEq, Eq, Hash, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum CallerPrincipal {
    /// Interactive human CLI or desktop GUI action outside a notebook cell.
    Human,
    /// An agent turn executing on behalf of a specific chat thread.
    AgentChat {
        chat_id: String,
    },
    /// Execution inside a notebook cell, preserving whether a human or agent triggered it.
    NotebookCell {
        notebook_id: String,
        cell_id: String,
        origin: ExecutionOrigin,
        #[facet(default)]
        chat_id: Option<String>,
    },
}
```

- `OperationAuthorizationDecisionRequest` adds:
  - `#[facet(default)] pub caller: Option<CallerPrincipal>` (populated on every v2 request; helper `effective_caller(&self) -> CallerPrincipal` derives a fallback from legacy `origin` + `scope_context` when replaying v1 records).
  - Existing `origin` and `scope_context` remain populated for backward compatibility with v1 scopes and logs (`scope_context` retains execution-instance IDs like `turn_id`, `tool_call_id`, `cell_run_id`, `expression_digest`, and gains additive `#[facet(default)] pub surface: Option<ExpressionSurface>` from [reflected-ui-omnibar-spec.md](reflected-ui-omnibar-spec.md) so rules can inspect both `$request.caller` and `$request.surface` from Slice `2.1b` onward).

---

### 2.3 Hybrid `ValueProvenance` and `DisclosurePolicy` (`cloud_terrastodon_execution` + `cloud_terrastodon_app`)

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum DisclosurePolicy {
    /// Output may be shared with a model subject to normal token/size limits.
    #[default]
    ModelVisible,
    /// Output must not be revealed to a model unless explicitly declassified by rule
    /// or approved by a human; it remains inspectable by humans and usable in pipes.
    Hidden,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum ProvenanceSource {
    /// Literal authored by a caller principal (human CLI/notebook text or agent tool call).
    Literal { author: CallerPrincipal },
    /// Value parsed from CLI flag/positional via Figue.
    CliArg { arg: String, author: CallerPrincipal },
    /// Value resolved from an environment variable via Figue.
    EnvVar { var: String },
    /// Value loaded from a configuration file via Figue.
    ConfigFile { path: String, key_path: String },
    /// Value populated from a Facet/Figue default.
    DefaultValue,
    /// Output produced by executing a registered operation.
    OperationOutput {
        operation: String,
        #[facet(default)]
        source_type: Option<String>,
        #[facet(default)]
        tool_call_id: Option<String>,
        #[facet(default)]
        cell_run_id: Option<String>,
    },
    /// Projection step from a parent source (e.g., `AzureResourceGroup` -> `.name`).
    ProjectedField {
        parent_type: String,
        field_path: String,
    },
    /// Synthetic metadata safe to inspect (e.g., `shape` or `count`).
    DerivedMetadata { kind: String },
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Facet)]
pub struct ValueProvenance {
    /// Default origin set for the entire value (O(1) for uniform lists/records).
    #[facet(default)]
    pub sources: Vec<ProvenanceSource>,
    /// Disclosure ceiling for the value (`Hidden` dominates `ModelVisible`).
    #[facet(default)]
    pub disclosure: DisclosurePolicy,
    /// Sparse per-field provenance overrides populated only when transforms mix origins
    /// (e.g. `extend`, multi-field `select`, `map` constructing mixed objects).
    #[facet(default)]
    pub fields: BTreeMap<String, ValueProvenance>,
}
```

#### Provenance propagation invariants
1. **Zero-copy default:** `CliOutput::facet(value)` attaches one `ValueProvenance` with `OperationOutput { operation, source_type }` and empty `fields`. A 5,000-row `Vec<AzureResourceGroup>` allocates **O(1)** provenance metadata.
2. **Single-field projection (`select name`):** Preserves parent `sources` + appends `ProjectedField { parent_type, field_path: "name" }` and preserves `disclosure`. If `fields` contains an entry for `"name"`, that entry replaces the default cleanly.
3. **Mixed transforms (`extend { tag: "audit", owner: $x }`):** Keeps parent default provenance for existing fields and writes sparse entries only for `"tag"` (`Literal`) and `"owner"` (`$x.provenance`).
4. **Conservative join (`merge`):** Combining values (string interpolation, arithmetic/concat, heterogeneous list merge) computes:
   - `sources = dedup_union(lhs.sources, rhs.sources)`
   - `disclosure = max(lhs.disclosure, rhs.disclosure)` (`Hidden > ModelVisible`)
5. **Strict non-interference:** Any value with `disclosure == Hidden` keeps `Hidden` through `var set`, `$var`, `select`, `where`, `map`, `extend`, `for-each`, and row splats. Only two paths can reveal data derived from a `Hidden` value to a model:
   - A `ShellRuleExpression` returns an explicit `declassify` verdict for the evaluated projection (for example, `shape`, `count`, or an explicitly allowed `ProjectedField` such as `AzureResourceGroup.name`).
   - A human explicitly approves disclosure in the review flow.
6. **Human-visible hidden embeds:** When an agent runs `az resource-group list | hide` (producing tool result `#N`), the model receives only an opaque receipt (`Tool result #N stored (hidden from model; 142 items, type Vec<AzureResourceGroup>). Reference it in your reply with [[tool-result:#N]] to show it to the user, or pipe it into shape/count/other commands.`). When the assistant writes `[[tool-result:#N]]` in its Markdown response, the UI resolves result `#N` from the thread/notebook result store and renders the full interactive table/view for the human without injecting its bytes into the model context.

---

### 2.4 Hybrid resource capabilities (Level 1 live handles + Level 2 durable ownership)

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum ResourceKind {
    LiveFileHandle,
    LiveStreamHandle,
    Chat,
    ChatDraft,
    ChatContextDraft,
    Notebook,
    NotebookCell,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum ResourceCapabilityRight {
    Read,
    Write,
    Append,
    Commit,
    Delete,
    Cancel,
    Grant,
}

/// Factual resource metadata resolved before rule evaluation.
/// Carries zero embedded policy; rules inspect these fields directly.
#[derive(Debug, Clone, PartialEq, Eq, Facet)]
pub struct ResourceDescriptor {
    pub kind: ResourceKind,
    pub id: String,
    pub owner: CallerPrincipal,
    /// Present when backed by an unforgeable live handle in `LiveHandleRegistry`.
    #[facet(default)]
    pub live_handle_id: Option<Uuid>,
    /// Rights carried by this handle view (for attenuated handles, a strict subset of
    /// the root handle's rights; for durable resources, the requested operation's target rights).
    #[facet(default)]
    pub rights: Vec<ResourceCapabilityRight>,
    /// True if the handle or durable resource has been revoked/closed.
    #[facet(default)]
    pub revoked: bool,
    /// Optional human-readable target label (e.g. canonical file path or draft title).
    #[facet(default)]
    pub label: Option<String>,
}
```

#### Level 1 (`LiveHandleRegistry`) vs. Level 2 (durable ownership) mechanics
- **Level 1 — Ephemeral live handles:**
  - Opening a file (`open <path>`) or starting a stream creates a host-owned entry in `LiveHandleRegistry` with `(handle_id: Uuid, owner: CallerPrincipal, rights: BTreeSet<ResourceCapabilityRight>, revoked: AtomicBool)` and wraps a strong `Arc<LiveHandleInner>` inside `CliOutput`.
  - **Attenuated views** wrap the same underlying `Arc<LiveHandleInner>` with a narrower `rights` subset (for example, `Read`-only view of a `Read+Write` handle) and share the root `revoked: AtomicBool`.
  - **Cleanup on drop:** When the last `Arc<LiveHandleInner>` drops (variable unset or session ends), the underlying OS file/stream closes automatically.
  - **Immediate revocation:** Calling `LiveHandleRegistry::revoke(handle_id)` sets `revoked = true` and immediately closes/cancels the underlying OS handle. Any held handle clone resolves with `ResourceDescriptor { revoked: true, .. }`, which built-in rule `built-in:revoked-resource-deny` rejects immediately.
  - **Unforgeability:** A handle operation accepts a `CliOutput` renderer downcast (`output.renderer::<LiveHandle>()`) from `pipeline_input` or a live variable—never a raw string UUID typed by an agent.
- **Level 2 — Durable persisted resources (`ChatDraft`, `ChatContextDraft`, `Notebook`, `Chat`):**
  - Replace `author: ExecutionOrigin` with `owner: CallerPrincipal` (with additive `#[facet(default)]` deserialization fallback from legacy `author` so existing NDJSON files load cleanly).
  - Before any `agent chat *`, `notebook *`, or handle command evaluates authorization, its resolver populates `OperationAuthorizationDecisionRequest.resources` with the factual `ResourceDescriptor`s (owner, kind, id, revoked status, requested rights).
  - **No duplicate Rust ACL:** Hardcoded `if chat_id != caller_thread_id { bail!(...) }` checks in `agent_chat_cli.rs` and `command_profile.rs` are replaced by built-in v2 `ShellRuleExpression` rules inspecting `$request.resources` and `$request.caller`.

---

### 2.5 Structured `pipeline_input` and `argument_provenance` on `OperationAuthorizationDecisionRequest`

```rust
#[derive(Debug, Clone, PartialEq, Eq, Facet)]
pub struct PipelineInputAuthorization {
    /// Facet type/shape name of the piped `CliOutput` (e.g. `Vec<AzureResourceGroup>` or `LiveFileHandle`).
    pub shape: String,
    /// Canonicalized scalar/small-record value when materializable within a bounded preview cap,
    /// or `None` for opaque/oversized/live-handle payloads.
    #[facet(default)]
    pub canonical_value: Option<CanonicalOperationArguments>,
    /// Target CLI parameter name when the stage binds pipeline input into a named argument.
    #[facet(default)]
    pub bound_field: Option<String>,
    /// Live handle descriptor when the piped value carries an unforgeable Level 1 handle.
    #[facet(default)]
    pub handle: Option<ResourceDescriptor>,
    /// Full provenance and disclosure ceiling of the piped value.
    #[facet(default)]
    pub provenance: ValueProvenance,
}
```

`OperationAuthorizationDecisionRequest` gains four additive `#[facet(default)]` fields:
- `pub caller: Option<CallerPrincipal>`
- `pub pipeline_input: Option<PipelineInputAuthorization>`
- `pub resources: Vec<ResourceDescriptor>`
- `pub argument_provenance: BTreeMap<String, ValueProvenance>` (populated from `teamy-figue`'s `DriverOutput::field_provenance()` merged with shell-level `$var` / pipeline binding origins)

Commands using `bind_pipeline_input` now pass typed `CliOutput` values (or canonicalized typed bindings) directly rather than stringifying handles or structured objects into raw CLI tokens and re-parsing them.

---

### 2.6 Upgraded `ShellRuleExpression`, `OperationAuthorizationArgumentMatch`, and built-in v2 rules

#### `ShellRuleExpression` language upgrades
1. **Optional-tolerant field navigation:**
   - Navigating `$request.arguments.chat_id`, `$request.caller.chat_id`, `$request.pipeline_input.provenance.disclosure`, or `$request.resources` returns `null` when an `Option` is `None` or an object field is absent, instead of aborting `ShellRuleEngine` with a fatal error.
   - `CanonicalOperationArguments` unwraps transparently for field navigation (eliminating `| from json | select value | select ...`).
2. **Dynamic `$request` comparisons and collection predicates:**
   - `ShellRowValueExpression` receives read-only `&ShellVariables` (holding `$request`), enabling direct expressions such as:
     - `$request.arguments.chat_id == $request.caller.chat_id`
     - `$request.resources | any { $_.owner != $request.caller }`
     - `$request.resources | any { $_.revoked == true }`
     - `$request.pipeline_input.provenance.disclosure == "hidden"`
   - `is` keeps backward compatibility for static literals while `==` / `!=` / `in` support dynamic right-hand expressions.
3. **Rule verdict commands:**
   - Existing `permit` and `deny`.
   - New `declassify [--field <path>...] [--metadata-only] [--reason <text>]` command evaluated during the post-execution disclosure phase (valid only in disclosure rules; ignored/rejected statically in pre-execution admission rules, or scoped via explicit rule phase `RulePhase::Admission | RulePhase::Disclosure`).

#### Upgraded `OperationAuthorizationArgumentMatch` (saved permits & caller-relative matching)
Add additive variants (keeping all 4 existing variants intact for `decision-log.ndjson` compatibility):
- `CallerRelative { reviewed: CanonicalOperationArguments, caller_bound_fields: Vec<String> }`: listed fields must match the active `$request.caller`'s corresponding identity (`chat_id` / `notebook_id` / `cell_id`) at evaluation time; remaining fields match `reviewed`.
- `ResourceCapability { kind: ResourceKind, resource_id: String, required_rights: Vec<ResourceCapabilityRight>, grantee: CallerPrincipal }`: explicit cross-principal or attenuated resource grant (revoked by appending a revocation entry referencing `permit_id` to `decision-log.ndjson`).
- `PipelineInputMatch { shape: Option<String>, allowed_disclosure: Option<DisclosurePolicy>, require_handle_owner: bool }`: optional companion predicate on `OperationAuthorizationPermitDetails` (`#[facet(default)] pub pipeline_match: Option<PipelineInputMatch>`).

#### Shipped built-in v2 rules (replacing hardcoded Rust checks)
| Built-in Rule ID | Phase | Effect | Replaces |
| --- | --- | --- | --- |
| `built-in:revoked-resource-deny` | Admission | `deny` if any `$request.resources` has `revoked == true`. | New fail-closed revocation invariant. |
| `built-in:agent-chat-owner-scope` | Admission | For `AgentChat` callers targeting `agent chat *` read/write operations: `permit` when target `chat_id == caller.chat_id` and `resource.owner == caller`; abstain (falls through to human grant / Ask) when crossing to another chat or listing all chats. | Hardcoded `chat_id == caller_thread_id` checks in `agent_chat_cli.rs` and `command_profile.rs`. |
| `built-in:agent-draft-owner-scope` | Admission | For `AgentChat` callers editing/committing a `ChatDraft` or `ChatContextDraft`: `permit` when `resource.owner == caller`; abstain when owned by another principal (e.g. human unsent draft or Chat B's draft). | Hardcoded `author == ExecutionOrigin::User` draft guard + `ask_by_default` on context rewrite commands. |
| `built-in:agent-live-handle-access` | Admission | For operations consuming a `LiveHandle` in `pipeline_input`: `permit` when `!handle.revoked`, `handle.owner == caller`, and `handle.rights` covers the operation's required rights; abstain otherwise (allowing explicit human `ResourceCapability` grants to transfer attenuated access). | New Cap'n Proto Level 1 handle rule. |
| `built-in:as-without-max-tokens` | Admission | Existing rule simplified with optional-tolerant navigation (`$request.arguments.max_tokens == null`). | Existing v1 rule (removes `from json` workaround). |
| `built-in:azure-explicit-identity` | Admission | Existing rule simplified with optional-tolerant navigation. | Existing v1 rule. |
| `built-in:azure-devops-explicit-identity` | Admission | Existing rule simplified with optional-tolerant navigation. | Existing v1 rule. |
| `built-in:hidden-output-non-interference` | Disclosure | When output `provenance.disclosure == Hidden`, withhold from model unless another disclosure rule explicitly declassifies the projection (`shape`, `count`, or user-configured field declassification rule) or a human approves disclosure. | New zero-trust disclosure floor. |
| `built-in:declassify-metadata` | Disclosure | Declassifies `DerivedMetadata` projections (`shape`, `count`) on `Hidden` values so agents can inspect schema and cardinality without reading payload bytes. | Enables zero-trust `cmd \| hide` + `shape`/`count` workflows. |
| `built-in:unexecuted-parse-rejection-disclosure` | Disclosure | Evaluates whether unexecuted syntax/parse rejections (which ran zero commands and read zero service data) bypass interactive disclosure review cleanly while still honoring hard `Deny` / secret-redaction rules. | Resolves Dec 14 review-on-parse-failure friction transparently in rules. |

---

### 2.7 Typed `ReviewResponseDraft` (making invalid review states unrepresentable)

Previously, the review card presented an expanded `Permit options` panel (`Scope`, `Arguments: Equivalent arguments`, `Valid for`, `Timeout`, `Call budget`) *alongside* separate action buttons (`Permit once`, `Permit once, decide after results`, `Grant permit (This notebook, 8 hours)`, `Permit always with these arguments`, `Permit always with any arguments`, `Deny and continue`, `Deny and stop`), allowing contradictory UI states (e.g. `Arguments = Equivalent arguments` while clicking `Permit always with any arguments`).

In Phase 2.1, the review card edits a single strongly typed `ReviewResponseDraft` enum and submits it with one `Submit` button (plus optional 1-click preset buttons that construct and immediately submit a valid `ReviewResponseDraft` variant without contradicting the draft form):

```rust
#[derive(Debug, Clone, PartialEq, Eq, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum ReviewResponseDraft {
    Permit(PermitResponseDraft),
    Deny(DenyResponseDraft),
}

#[derive(Debug, Clone, PartialEq, Eq, Facet)]
pub struct PermitResponseDraft {
    pub scope: OperationAuthorizationScope,
    pub argument_match: OperationAuthorizationArgumentMatch,
    #[facet(default)]
    pub pipeline_match: Option<PipelineInputMatch>,
    #[facet(default)]
    pub grant_timespan: Option<Span>,
    #[facet(default)]
    pub execution_timeout: Option<Duration>,
    #[facet(default)]
    pub max_uses: Option<u64>,
    pub output_disclosure: OutputDisclosureChoice,
    #[facet(default)]
    pub note: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum OutputDisclosureChoice {
    ShareAutomatically,
    ReviewOutputFirst,
    KeepHiddenFromModel,
}

#[derive(Debug, Clone, PartialEq, Eq, Facet)]
pub struct DenyResponseDraft {
    pub scope: OperationAuthorizationScope,
    pub continuation: DenyContinuationMode,
    #[facet(default)]
    pub reason: Option<String>,
    pub share_reason_with_model: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum DenyContinuationMode {
    ContinueTurn,
    StopTurn,
}
```

- Switching top-level `Permit` ↔ `Deny` swaps the visible draft fields immediately via Facet-driven UI bindings.
- `Submit` validates and converts `ReviewResponseDraft` directly into `OperationAuthorizationDecisionResponse` + turn control directive (zero permutation buttons that ignore form controls).
- Optional compact quick-action pills (e.g. `Allow once`, `Deny`) are defined strictly as factory functions returning a concrete `ReviewResponseDraft` and routing through the exact same `submit(draft)` transition.

---

### 2.8 Narrow `teamy-figue` provenance API

In the sibling `figue` repository (branch `feat/teamy/positional-enum-help`, before publishing `teamy-figue 6.0.0-rc.11`):
- Re-export `pub use crate::provenance::{ConfigFile, Provenance};` from `figue/src/lib.rs`.
- Add two read-only methods on `DriverOutput<T>` (`figue/src/driver.rs`):
  - `pub fn merged_config(&self) -> &ConfigValue`
  - `pub fn field_provenance(&self) -> BTreeMap<String, Provenance>` (walks `self.merged_config` and collects dot-delimited field paths whose `Sourced<T>` node carries `Some(Provenance)`).
- Keep `span_registry`, `merge`, `value_builder`, and mutable internals `pub(crate)`.
- `cloud_terrastodon_app` maps `figue::Provenance` → `cloud_terrastodon_execution::ProvenanceSource` alongside the active `CallerPrincipal` when preparing a command's `OperationAuthorizationDecisionRequest`.

---

## 3. Explicit state machines

### 3.1 Operation admission and zero-trust disclosure lifecycle

```mermaid
stateDiagram-v2
    [*] --> Prepared: Parse stage + Figue provenance
    Prepared --> ResourceResolved: Resolve live handles & durable owner descriptors
    ResourceResolved --> ResourceMissing: Live handle ID not found in registry
    ResourceMissing --> [*]

    ResourceResolved --> AdmissionEvaluating: Run ShellRuleEngine (Admission phase)
    AdmissionEvaluating --> Denied: Any rule denies (deny wins)
    AdmissionEvaluating --> Permitted: Rule permits & no deny
    AdmissionEvaluating --> DecisionLogLookup: All rules abstain

    DecisionLogLookup --> Permitted: Active non-revoked grant matches (scope + args + caller + pipeline)
    DecisionLogLookup --> Denied: Active deny entry matches
    DecisionLogLookup --> AwaitingReview: No match (fail-closed Ask)

    AwaitingReview --> DraftingResponse: Human opens typed ReviewResponseDraft
    DraftingResponse --> Denied: Submit(Deny) -> log if persistent
    DraftingResponse --> Permitted: Submit(Permit) -> log if persistent
    AwaitingReview --> Cancelled: CancellationScope triggered

    Permitted --> Executing: Charge max_uses only after all stacked policies admit
    Executing --> Cancelled: Cancelled during execution
    Executing --> Failed: Operation returned error
    Executing --> OutputProduced: CliOutput + propagated ValueProvenance

    OutputProduced --> DisclosureEvaluating: Run Disclosure rules on ValueProvenance + OutputDisclosureChoice
    DisclosureEvaluating --> ModelVisible: ModelVisible & within token budget
    DisclosureEvaluating --> DeclassifiedProjection: Hidden value matched explicit declassify rule (e.g. shape/count/field)
    DisclosureEvaluating --> WithheldForModel: Hidden (or user chose KeepHiddenFromModel / oversized)
    DisclosureEvaluating --> AwaitingDisclosureReview: User chose ReviewOutputFirst

    AwaitingDisclosureReview --> ModelVisible: Human approves sharing
    AwaitingDisclosureReview --> WithheldForModel: Human withholds
    AwaitingDisclosureReview --> Cancelled: Cancelled while awaiting review

    WithheldForModel --> HumanEmbedded: Assistant references [[tool-result:#N]] (rendered for human only)
    ModelVisible --> [*]
    DeclassifiedProjection --> [*]
    HumanEmbedded --> [*]
    Denied --> [*]
    Failed --> [*]
    Cancelled --> [*]
```

#### Key transition invariants
- **No policy bypass:** `ResourceResolved` never enforces ACLs in Rust; it only translates live handles / persisted records into `ResourceDescriptor` facts.
- **No partial permit burn:** Stacked policies remain read-only during `inspect`; `max_uses` decrements only once the entire policy stack reaches `Permitted`.
- **No cancellation → `AwaitingDisclosureReview`:** Cancellation during `Executing` transitions directly to `Cancelled` (preserving Track 1 Phase 1.4 invariant).
- **Non-interference across turns:** Moving a `WithheldForModel` result into `ShellVariables` (`$x`) keeps `ValueProvenance.disclosure == Hidden`; later reads of `$x` enter `DisclosureEvaluating` with `Hidden` intact.

---

### 3.2 Resource capability & handle lifecycle (Level 1 + Level 2)

```mermaid
stateDiagram-v2
    [*] --> Minted: Creator runs open / create / start-stream
    Minted --> Active: Level 1 -> insert LiveHandleRegistry(owner, rights)\nLevel 2 -> persist owner: CallerPrincipal

    Active --> AttenuatedView: Creator derives narrower handle view (subset of rights, shared revoked flag)
    AttenuatedView --> Active: Same root lifecycle
    Active --> CrossPrincipalGranted: Human submits Permit with ResourceCapability grant in decision-log.ndjson

    CrossPrincipalGranted --> Active: Grant revoked via revocation entry in decision-log.ndjson
    Active --> Revoked: Explicit revoke -> Level 1 flips AtomicBool & closes OS resource;\nLevel 2 marks revoked=true
    AttenuatedView --> Revoked: Root revoked (all views fail closed immediately)
    Active --> ClosedOnDrop: Level 1 last Arc<LiveHandleInner> dropped -> close OS resource

    Revoked --> [*]
    ClosedOnDrop --> [*]
```

#### Key capability invariants
- **Monotonic attenuation:** An attenuated handle view's `rights` must be a subset of its parent handle's `rights` (`child.rights ⊆ parent.rights`), enforced by constructor.
- **Immediate revocation:** Setting `revoked = true` on a Level 1 root immediately invalidates all clones and attenuated views before the next operation's `AdmissionEvaluating` step (`built-in:revoked-resource-deny`).
- **No ambient cross-principal leakage:** Level 1 handles live in the owning session's `ShellVariables`; Level 2 resources carry `owner: CallerPrincipal` so `built-in:agent-chat-owner-scope` and `built-in:agent-draft-owner-scope` fail closed across principals until a human records an explicit grant.

---

### 3.3 Typed review response drafting lifecycle

```mermaid
stateDiagram-v2
    [*] --> Idle
    Idle --> DraftingPermit: Request enters AwaitingReview (default valid PermitResponseDraft)
    DraftingPermit --> DraftingDeny: User switches top-level variant to Deny
    DraftingDeny --> DraftingPermit: User switches top-level variant to Permit
    DraftingPermit --> DraftingPermit: Edit scope / argument_match / pipeline_match / timespan / timeout / max_uses / disclosure
    DraftingDeny --> DraftingDeny: Edit scope / continuation / reason / share_reason
    DraftingPermit --> Submitted: Click Submit or 1-click valid preset
    DraftingDeny --> Submitted: Click Submit or 1-click valid Deny preset
    Submitted --> Persisted: Append OperationAuthorizationDecisionResponse to decision-log.ndjson (if persistent)
    Persisted --> [*]
```

---

## 4. Schema evolution and backward compatibility (`decision-log.ndjson`)

- Every new field on `OperationAuthorizationDecisionRequest`, `OperationAuthorizationPermitDetails`, `OperationAuthorizationScopeContext`, `ChatDraft`, and `ChatContextDraft` carries `#[facet(default)]`.
- Legacy v1 `decision-log.ndjson` entries with `origin` + `scope_context` (no `caller`, `pipeline_input`, `resources`, `argument_provenance`, or `pipeline_match`) deserialize cleanly and evaluate identically via `effective_caller()`.
- Legacy `ChatDraft` / `ChatContextDraft` records with `author: ExecutionOrigin` map `User` → `CallerPrincipal::Human` and `Agent` → `CallerPrincipal::AgentChat { chat_id }` on load.
- Revocation appends a new `OperationAuthorizationDecisionLogEntry::RevokePermit { permit_id, revoked_at, reason }` entry (append-only, preserving audit history and existing OS file locking / torn-tail recovery).

---

## 5. Phased implementation slices (for execution after spec sign-off)

Each slice is independently reviewable, lint-clean (`-D warnings`), and verified with offline unit/integration tests (and can leverage Makepad `relax test` for rapid iteration on `cloud_terrastodon_execution` / `cloud_terrastodon_shell`, followed by Cargo + `./check-all.ps1` at slice gates).

1. **Slice 2.1a — `teamy-figue` narrow provenance export:** Export `Provenance`, `ConfigFile`, `DriverOutput::merged_config()`, and `DriverOutput::field_provenance()` on local `feat/teamy/positional-enum-help` with unit tests.
2. **Slice 2.1b — Core v2 execution & provenance types (`cloud_terrastodon_execution` + `cloud_terrastodon_app`):** Add `CallerPrincipal`, `ExpressionSurface` (on `OperationAuthorizationScopeContext`), `ValueProvenance`, `ProvenanceSource`, `DisclosurePolicy`, `ResourceDescriptor`, `LiveHandleRegistry`, `PipelineInputAuthorization`, `ReviewResponseDraft`, `CallerRelative` / `ResourceCapability` matchers, and additive `decision-log.ndjson` revocation + backward-compatibility tests. Wire `ValueProvenance` onto `CliOutput` and Figue provenance bridging in `cloud_terrastodon_app`.
3. **Slice 2.1c — `ShellRuleExpression` v2 upgrades & built-in rules (`cloud_terrastodon_shell`):** Optional-tolerant field traversal, dynamic `$request` comparisons, `RulePhase::Disclosure` + `declassify`, built-in v2 ownership/handle/disclosure rules, removal of hardcoded Rust chat-scoping and `ask_by_default` flags, `owner: CallerPrincipal` on drafts, `ValueProvenance` propagation across pipeline commands, `hide` command, and `ChatDriver` non-interference + declassification tests.
4. **Slice 2.1d — Unified typed `ReviewResponseDraft` UI & human-embedded hidden results (`cloud_terrastodon_ui_egui`):** Replace contradictory review buttons/dropdowns in **both** Agent Chat and Notebook cell approvals (`notebook_cell.rs`, `notebook_cell_approval.rs`, retiring raw `{arguments:#?}` / `PermitDraft::for_cell` 1-use defaults) with the shared typed `ReviewResponseDraft` editor + `Submit` + valid presets, render `[[tool-result:#N]]` embeds in assistant Markdown for hidden results, expose handle/grant revocation in Permissions UI, and add headless multi-frame regression tests.

---

## 6. Verification gates

- `../figue`: `cargo clippy --all-targets -- -D warnings` and `cargo test --all-features -- --test-threads=1`
- Cloud Terrastodon per slice:
  - Fast loop: `relax test --allow-c cloud_terrastodon_shell --lib` / `cargo test --offline --locked --lib -p cloud_terrastodon_execution -p cloud_terrastodon_app -p cloud_terrastodon_shell -p cloud_terrastodon_ui_egui`
  - Required regression coverage:
    - Legacy v1 `decision-log.ndjson` & legacy `ChatDraft` / `ChatContextDraft` round-trip compatibility
    - Caller-relative rule & saved permit matching (Chat A owns Draft A, cannot touch Draft B without explicit grant)
    - Level 1 live handle attenuation (`Read+Write` -> `Read`) and immediate revocation fail-closed behavior
    - Pipeline-input authorization without string round-tripping (`bind_pipeline_input` and direct `CliOutput` sinks)
    - Hybrid `ValueProvenance` propagation (`select`, `extend`, `map`, conservative taint union on joins) + Figue CLI/env/file provenance flow
    - Zero-trust `hide` strict non-interference across variables/pipes, `shape`/`count` metadata declassification, custom field declassification, and human-only `[[tool-result:#N]]` embedding
    - Headless multi-frame egui tests for `ReviewResponseDraft` (switching Permit ↔ Deny, impossible contradictory states, Submit, 1-click valid presets)
- Final Phase 2.1 gate: `./check-all.ps1` exits 0 cleanly.
