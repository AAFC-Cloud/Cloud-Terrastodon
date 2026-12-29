# Authorization review, rule representations, and revision witnesses

Status: design follow-up to [Authorization engine v2](authorization-engine-v2-spec.md), prompted by the 2026-12-27 Agent Chat review of `help az`. This is a proposed model, not a claim that migration or new runtime behavior has shipped.

## 1. Make the reviewed authority visible

The choices are independent: **decision** (permit or deny), **boundary** (admission or result disclosure), **scope** (one occurrence, this conversation/notebook/cell, or explicitly global for the appropriate principal), **operation and argument match**, **lifetime and usage**, **execution timeout**, and **output disclosure**. A note is commentary, not a condition. No selection implicitly broadens another dimension.

Use the existing typed `ReviewResponseDraft`, `PermitResponseDraft`, `DenyResponseDraft`, `OperationAuthorizationScope`, and `OperationAuthorizationArgumentMatch` in `crates/execution/src`. Render variants and their relevant fields rather than loosely coupled UI booleans. Inline review and the notebook editor should share the same draft and validation; the CLI should operate on the same validated draft. A preview is inert and describes what Submit will actually do.

- Default to one call and structural exact match. For explicit reusable scopes, display all visible argument fields selected; clearing some restricts only to the fields that remain, and clearing all explicitly selects **any arguments to this operation**, not any operation. Preserve exact structural equality when all fields are checked, including field presence. Do not weaken hidden, unresolved or non-enumerable arguments, pipeline input, resources, caller identity, effect snapshot, or mandatory policy gates. Disable the broader matcher when these cannot be represented safely.
- Single occurrence has exactly one use, regardless of remembered form preferences; explicit reusable scope starts without an optional usage cap. Retain explicit user choices on switching scope but do not reuse a one-call forced limit as the default for a reusable grant. The expiry control pairs a discrete slider (1, 5, 10, 15, 30 min; 1, 2, 4, 8 h; separately labelled no expiry) with an editable ISO 8601 duration and supported human shorthand. Invalid, zero or negative input blocks submission. The time limit for execution is separate from the grant lifetime.
- Show the actual target identifiers (or safe abbreviated text with a full inspectable value), origin, argument wildcard or pinned fields, expiry semantics, use limit, timeout, output sharing choice and any reviewed resource constraints. For denials, show the reason and continuation. Changing the selector never grants anything; only explicit submission creates authority.

For `help az`, the user should be able to intentionally choose same chat, any arguments of the help operation. This must not grant access to all Azure operations; **help is not execute**. Never disable a mandatory chat/hidden-output guard in order to achieve a convenient preview.

## 2. One meaning, two representations (not two policy engines)

`crates/shell/src/agent_rule_definition.rs` already stores validated `ShellRuleExpression` and `AgentRuleRevision` distinguishes reviewed revisions. `crates/execution/src/permit_response_draft.rs` produces a separate persisted `OperationAuthorizationPermitDetails` with actual scope, usage, expiry, input/resource rights, and approved action-subspace snapshot. `crates/shell/src/permit_command.rs::validate_flags` deliberately rejects `--timespan` and `--max-uses` for stateless rules; evaluating a rule afresh cannot implement a conserved use counter or expiry anchored at review time. The `review respond`/persisted grant path remains required for these. A shell preview that says otherwise would mislead the reviewer.

Propose a restricted editor model with a typed boundary, scope target, operation selector, predicates and outcome, including the separate lifetime-bearing grant variant. Compile a stateless rule draft to canonical validated CT shell source; validate that the execution/disclosure gate and any stable identity guard are present and the selected outcome matches the editor. For persisted grants, preview the complete typed grant and exact CLI/JSON submission rather than presenting a partial predicate as the whole rule. If we later introduce a grant-reference expression, it must read an immutable grant definition and use the existing atomic charge/revocation mechanism, not create a fresh permit on every evaluation.

Example suggested *predicate* (synthetic ID, not a grant or a runnable claim):

```ct
if { $request | is Execution } {
    if { $request.effective_caller().chat_id() | is '"chat-example"' } {
        if { $request.operation | is '"example::HelpCommand"' } { permit --any-args --scope thread }
    }
}
```

The ID gate matters: `--scope thread` alone resolves the active request's thread, not the original reviewer's thread (`crates/shell/src/rule_decision_scope_arg.rs`). For one-call authority, use host-issued attempt identity plus caller, not only a user-controlled string or tool call name. For global grants preserve principal separation (`GlobalForOrigin`, not blanket `Global`). Keep actual runtime scope enforcement in the grant/decision layer, even when source includes corresponding predicates.

Reverse conversion is partial: parse and statically validate source, then recognize a conservative normal form of typed predicates/decisions. If the rule contains unsupported branching, aliases, methods or dynamic commands, display source-only with a reason and keep it unchanged. Round-tripping structured -> canonical source -> structured is tested for the supported subset; never silently convert an arbitrary expression to a weaker inferred structured rule. Generated UI text and localized labels must not be identifiers. Typed literals such as `ResultDisclosureOutcomeKind::PrepareError` illustrate type-aware predicates rather than serialized spellings.

AST/control-flow analysis is useful for *indexing, explanation and finding candidate scope constraints*, but not sufficient as a new authority boundary. An equality on a chat ID may occur inside an untaken branch, a deny branch, negation, or be overridden by another permit path. If indexing skips rules, only do so when a conservative analysis proves that no outcome can be emitted for the request; otherwise evaluate it. Do not use a cache or a label derived from an AST as permission. Preserve deny dominance, explicit review, mandatory baselines, disclosure separation and atomic budget charging.

## 3. Historical rule witnesses, with deduplication

Current source findings:

- `crates/shell/src/agent_rule_revision.rs` and `agent_rule_record.rs` have revision numbers, current plus previous while awaiting review; reviewing a revision drops `previous`. `agent_approval_store.rs::delete_profile_rule` can remove inactive rules. That is not a permanent archive of every historical definition.
- `agent_rule_catalog.rs::active_shell_rules` converts active records to `ShellRuleEntry { id, expression }`; the revision number is not carried in that execution entry. `shell_rule_engine.rs::evaluate_rules` records only contributing non-abstaining rule IDs and verdicts, and can short-circuit on denial. `rule_history_entry.rs` keeps safe operation labels, effects, phase, IDs and `RuleContribution`, without raw arguments or rule source. This means the present view cannot reconstruct every evaluated definition or reliably distinguish an abstention from an unreached rule after a later deletion.
- `rule_history.rs` limits the history file to 2 MiB and the list to 500; history append failure cannot alter an already-live decision. `crates/execution/src/operation_authorization_decision_log.rs` separately records grants and charge/revocation events, and rechecks under writer locks. Do not substitute a history log for that authority ledger.

Proposed additive data model (pseudocode, not compiled API):

```rust
struct RuleRevisionRef { profile: ProfileId, rule: RuleId, revision: u32, digest: DefinitionDigest }
struct PolicySnapshot { id: PolicySnapshotId, schema: SchemaVersion,
    engine: EvaluatorVersion, registry: RegistryFingerprint,
    ordered_active_rules: Vec<RuleRevisionRef>, mandatory_baselines: Vec<RuleRevisionRef> }
enum RuleEvaluationOutcome { Permit, Deny, Ask, Abstain, Error, NotEvaluated }
struct RuleWitness { rule_index: u32, outcome: RuleEvaluationOutcome }
struct AuthorizationCheckWitness { check_id: RuleCheckId, phase: RulePhase,
    request_occurrence: AttemptId, profile_snapshot: PolicySnapshotId,
    evaluated: Vec<RuleWitness>, final_outcome: RuleVerdict,
    authority_receipt: Option<PermitChargeOrReviewReceiptId> }
```

Store the immutable, ordered policy snapshot once per canonical definition set (include revision state, schema/engine/registry version and mandatory baseline order). A check retains the snapshot ID and compact ordered outcome vector, with explicit `NotEvaluated` for the suffix skipped by a short-circuit. It still owns its check ID, timestamp, scope/caller/phase metadata and final result; query reconstructs the historical view by reference. Treat evaluation failure, evaluator cancellation and unavailable archived evidence as distinct states. A preview check is not an admission receipt. Retain the separate actual charge/review/disclosure receipts and link only when an authoritative record exists. Do not fabricate successful receipts from a preview.

Raw rule definitions can contain literal account values, resource identifiers, paths, or even secrets. Current history intentionally excludes them. Do not introduce raw source into the existing metadata log, model output, or global export. Start by retaining safe revision identities and outcomes, then introduce a dedicated private revision archive with explicit retention/access boundaries for authorized human history, redacted previews by default, and a separately approved policy for full source archival. A digest proves identity, not confidentiality or content availability. Rule deletion/disable stops future authority irrespective of retained evidence. If only metadata remains, say “definition unavailable”; do not substitute the current same-name rule or reconstruct sensitive values. No authority can be recovered from an archived check or hash.

## 4. Implementation order and acceptance checks

1. Improve the existing editor, keeping current admission/disclosure semantics. Test exact structural match, partial fields, intentional wildcard, hidden-input safety, one-use occurrence, explicit origin-scoped global selection, durations, non-destructive preview, and notebook/chat parity with synthetic requests. No real grants in validation.
2. Capture a stable revision reference in active entries and metadata-only per-rule outcome trace, including skipped and failed evaluations. Tests: change/delete a previously matching rule, deny short-circuits, mixed admit/disclose, mandatory baseline, unchanged prior receipts, and a preview which consumes no use. Compare old/new authorization outcomes on the same fixtures; use the formal-model experiment for deny precedence and scope/charge invariants.
3. Introduce content-addressed policy snapshots and retention only after the metadata witness is correct. Measure storage against actual synthetic repeated-check workloads; ensure all retained check references resolve or report pruned evidence. Crash/restart, concurrent check/revision changes, profile forks, revoked grants and history-write failure must not affect the authorization outcome. Keep existing metadata-only legacy logs readable without claiming missing revision evidence.
4. Implement structured-to-source and source-to-structured conversion for a strictly defined subset; fuzz generated round-trips and compare rule decisions using the same inputs, including unknown IDs, branch combinations, missing/null fields, type mismatches, and nonconvertible expressions. Do not infer wider rule authority from equivalent text names.
5. Only after regression checks and review, enable the redesigned UI, schema changes and retention policy. Expose semantic CLI inspect/preview/apply, audit lookup by check ID and revision ID; never require input injection or expose raw credentials.
