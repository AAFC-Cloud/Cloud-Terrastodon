# One shell plan for execution and authorization

**Plan for `feature/ctmp`, 2026-12-18.** The implementation checkpoint
`36383502` includes the pending `run-as` and review work on `01d948dc`
and the numbered batches through 6B. Start with the [review handoff](ctmp-review-handoff.md)
for unresolved findings, review ranges and human sign-off. See
[verification](#verification) for the test results and workspace exception.
The structured rule index is an offline prototype. The subscription filter
is opt-in for hosts that own a private reader and a recipient policy. The
other [design cases](#deferred-design-cases) remain deferred.

## Pick a review batch

**Start with 1 and 2A together.** Observe the first stream read through
`var set` and `hide`, then make one declaration govern both preview and
execution. Keep the regression tests with the fix. This batch can land
without settling the rule format, calendar schedules or row filtering.

| Work item | Depends on | Evidence to bring to review |
| --- | --- | --- |
| [1](#step-1-observe-the-first-read) and [2A](#step-2a-declare-input-behavior-once) | Investigation | Both stream cases agree on the caller, resource, first read and disclosure. A denied read opens no cursor. |
| [2B](#step-2b-bind-the-declared-field) | 2A | Only the piped argument acquires the producer's restrictions. |
| [2C](#step-2c-bind-the-review-to-the-call) | 2B | A prepared call cannot be paired with another call's review, even on resume. |
| [3](#step-3-plan-every-executable-child) | 2C | Scope, retention, approval and notebook eligibility use the same nested plan. |
| [4](#step-4-enforce-access-at-the-resource-owner) | 3 | Only the resource owner can admit each read or control operation. |
| [5A](#step-5a-define-and-index-structured-rules) | Investigation | Typed rules round-trip and can be inspected without running commands. Can proceed alongside 1–4. |
| [5B](#step-5b-evaluate-and-charge-once) | 4 and 5A | One evaluator handles precedence, exact attempts, revocation, expiry and concurrent use. |
| [5C](#step-5c-share-review-and-persistence) | 5B | CLI, notebook and chat agree on submission, history and what reaches the model. |
| [5D](#step-5d-check-the-same-policy-on-every-route) | 5C | Equivalent principals and targets encounter the same policy through every adapter. |
| [6A](#step-6a-prove-a-bound-on-visible-rows) and [6B](#step-6b-enforce-release-to-each-recipient) | 5D | Prove a subscription bound, then enforce it at each release. |

The [work items](#refactor-sequence-and-evidence) give the checks and stopping
points. The [review notes](teamystyle-review-proposal.md) connect them to
TeamyStyle. The checklist records what the checkpoint implements.
The [open findings](ctmp-review-handoff.md#findings-to-resolve-before-merge)
qualify the evidence for steps 2C, 3 and 5. Design examples are proposals
wherever the evidence describes a narrower implementation.

## The case to protect

A human wants to find out whether an agent can enumerate a forbidden tenant
without giving a model the result if the policy is wrong. Start with inspection
in the notebook, using synthetic names here.

```text
auth preflight 'run-as agent { az rg list --tenant badone --account supersecret }'
```

Inspection should identify the effective principal, the resolved target or the
facts still needed, the applicable rules and the reason for each decision.
Inspection must avoid prompts, grant charges, stream subscriptions and target
operations. A missing account can make a broken denial rule look effective.
Use a resolvable local fixture. Check the matched rule ID and observe zero
service dispatches. Change only the tenant and verify the denial no longer
matches. Keep the example offline even when exercising the permitted path.

**A tenant test cannot prove a subscription restriction.** The current
[`az rg list` arguments](../../crates/azure_cli/src/resource_group/azure_resource_group_list_cli.rs)
select authentication. The [request](../../crates/azure/src/azure_resource_group_list_request.rs)
and [Resource Graph body](../../crates/azure/src/resource_graph_helper.rs)
do not select a permitted subset of subscriptions. A rule looking only for
an explicit forbidden subscription ID could miss that broad query.

Ask which promise is being tested.

- **Do not read outside the allowed subscriptions.** Check the set the
  operation can read before cache access, network dispatch or pulling a page.
  If the request is broad or its scope cannot be bounded, block the read.
  Adding a later `where` cannot undo it.
- **Do not show this recipient rows outside the allowed subscriptions.** If
  the read is independently permitted, the shell could keep the broad result
  private and prove a bound on what a trusted filter releases. No subscription
  flag is required for this promise. An unfiltered result stays withheld.
  The [row disclosure design](#subscription-limits-on-visible-rows) describes
  what the shell would need to prove before offering that behavior.

Both restrictions can apply to the same attempt. A successful test of one
says nothing about the other.

Manual play of the inner pipeline is a **real execution**. A permit can contact
the service. Route results and errors to the human notebook, with no automatic
chat, model request or entry in a conversation's tool results. This does not
sandbox the effects of an explicitly invoked command. Use an offline fixture
for development. Keep automatic play disabled for reachable caller switches.

Test the unexpected success case deliberately. Let an offline command return
a distinctive synthetic value. The human should see the permitted result.
Observe zero model deliveries, including errors and later transcript export.
Check that saving the result in a workspace or cell history does not silently
grant a chat access to it. Enforce this isolation at the output destination
independently of the rule being tested.

[Current behavior](../cli-egui-parity.md#shell-and-notebook-integration) uses
the notebook's agent profile and cell identity without a chat ID. Outside a
notebook a human switches to an anonymous agent. A real agent keeps its
identity. A cell test cannot prove what a particular chat's grants allow.
A future, separately authorized **inspect as this chat** could evaluate a
snapshot of that principal and scope without opening its output channel,
spending its grants or granting the right to act as it.

Use `run-as agent { ... }` to restrict all statements and nested work inside the block.
In `run-as agent { echo hi }; echo human`, the second statement inherits the
original caller. Starting a pipeline supplies no input. A command accepting
unit can accept that absence without inventing a data value. Preserve the
distinction between no input, an actual unit value and a value whose shape
is unknown.

## Shell behavior before this refactor

1. [`CloudTerrastodonShellExpression::from_str`](../../crates/shell/src/cloud_terrastodon_shell_expression.rs)
   takes a catalogue snapshot and splits top-level statements.
   [`ShellTokenStream`](../../crates/shell/src/shell_token_stream.rs) respects
   quoting and nesting. It emits literals, splats, blocks, arrays, pipes and
   semicolons. Quotes can be lost when a literal becomes a string.
2. `from_tokens` groups stages. `push_stage` lowers `$x.name` to a variable
   lookup and a projection. Assignment can lower to a pipeline ending in
   `variable set`. `parse_command` resolves provider commands or uses Figue
   and registered CLI schemas to decode a typed leaf. Unknown direct commands
   fail here. [`ShellPipelineStage`](../../crates/shell/src/shell_pipeline_stage.rs)
   carries executable arguments alongside optional review metadata.
3. There is a typed syntax tree in pieces. [`IfCommand`](../../crates/shell/src/if_command.rs)
   reflects strings and parses the condition and branches separately.
   [Row programs](../../crates/shell/src/shell_row_program.rs) have their own
   expressions and [pipeline stages](../../crates/shell/src/shell_row_pipeline_stage.rs).
   [`for-each`](../../crates/shell/src/for_each_command.rs) binds template
   arguments later. A reflected [`AgentShellStage`](../../crates/shell/src/agent_shell_stage.rs)
   describes a review. The full nested program spans several representations.
4. During preparation [`ShellScopeAnalyzer`](../../crates/shell/src/shell_scope_analyzer.rs)
   catches unbalanced frames and names known to have disappeared. It admits
   unknown workspace names and merges possible branch definitions.
   [`variable show`](../../crates/shell/src/variable_show_command.rs) can
   therefore discover a missing name at runtime. `plan_pipeline` checks shapes,
   using [registered planners](../../crates/shell/src/registered_pipeline_planner.rs)
   and a fallback command match. A shape query can replace earlier invocations
   with inspection.
5. Preparation derives callers and checks known inputs. [`auth preflight`](../../crates/shell/src/auth_preflight_cli.rs)
   separately walks branches, row templates and possible inputs.
   [Notebook analysis](../../crates/shell/src/notebook_agent_access.rs) walks
   executable paths again. [Execution](../../crates/shell/src/cloud_terrastodon_prepared_shell_expression.rs)
   pairs commands with reviews by position, binds actual values and checks
   admission. A read needed to bind an argument can require its own approval.
   Some checks already take place at runtime.

### Where two paths can disagree

These observations describe the starting tree. Steps 1 through 5C record
the reproduction, implementation and checks for these disagreements.

| Case | Disagreement to remove |
| --- | --- |
| `$heard \| var set copy \| run-as agent { count }` | [Variable assignment](../../crates/shell/src/variable_set_command.rs) without JSON stores a clone and returns the input, including a live handle. [Preflight](../../crates/shell/src/preflight_input.rs) can lose that producer because the [pass-through test](../../crates/shell/src/shell_stage_command.rs) only names a switch and bare echo. |
| `$heard \| hide \| run-as agent { count }` | Preflight retains the resource. [Stream consumption](../../crates/shell/src/stream_consumption.rs) can drain it first. Execution explicitly attaches a source receipt on that path for `if`. A hidden payload and a right to read its source are independent. |
| Bind one argument of a multi-field command | [`azdo org show`](../../crates/azure_devops_cli/src/organization/azure_devops_organization_show_cli.rs) binds the pipe to `organization`. [`mark_bound_arguments`](../../crates/shell/src/pipeline_authorization.rs) copies the pipe's provenance to every canonical field and records the bound field only if there is exactly one. |
| Resume a bound call | [`ShellExecutionPlan`](../../crates/shell/src/shell_execution_plan.rs) relies on a count and two ordered collections. [Chat resume](../../crates/shell/src/agent_chat/chat_binding.rs) reconstructs arguments and restores caller and provenance separately. |
| Deny two stages with Stop then Continue | [Chat](../../crates/ui_egui/src/agent_chat/durable_review.rs) preserves Stop. [Notebook submission](../../crates/ui_egui/src/notebook_cell/notebook_cell_approval.rs) overwrites the outcome. [CLI submission](../../crates/shell/src/review_respond_cli.rs) has independent persistence logic. |

## Architecture and design constraints

Keep the [authorization guarantees](authorization-engine-v2-spec.md), including
mandatory checks, restricted rule evaluation, revocation, disclosure limits
and durable compatibility. Keep existing restrictions on agent-origin row
commands and `for-each` during migration. This proposal changes how we enforce
those decisions. Any relaxation needs a separate decision.

### Parse once and retain structure

```mermaid
flowchart TD
    Text[CT source] --> Syntax[Typed syntax with source spans]
    Syntax --> Plan[One plan with scopes and dependencies]
    Plan --> Preview[Inspect known facts and flag unresolved checks]
    Plan --> Bind[Bind one selected occurrence]
    Bind --> Attempt[Immutable attempt]
    Attempt --> Check[Evaluate policy]
    Check -->|Deny| Stop[No dispatch]
    Check -->|Ask| Wait[Review this attempt]
    Wait -->|Deny or cancel| Stop
    Wait -->|Fresh answer for this attempt| Check
    Check -->|All requirements satisfied| Admit[Revalidate and reserve grants]
    Admit -->|Still valid| Run[Dispatch once]
    Admit -->|Stale| Stop
    Run -->|Next occurrence| Bind
```

Preview calls the same evaluator on known facts with no authority to prompt,
reserve or dispatch. Report unresolved checks as **Deferred** unless a known
veto already decides the outcome. A concrete check can narrow a set of
predicted possibilities. If it discovers a caller, effect or resource outside
the plan's declared possibilities, stop and require a new plan.

Use one Facet-reflected syntax representation for statements, pipelines,
conditionals, row expressions, templates, variable references, caller scopes
and calls. Keep source spans, the distinction between literal and computed
arguments, and each executable child. Distinguish data, inspection targets
and executable children. A quoted `echo` argument containing a command is data.

For example, parse the three operands of `if` into a condition program, a
then program and an optional else program. Facet can find fields of program
type, including those inside variants and collections. It cannot infer that
only one branch runs. Give the `if` construct one lowering rule that records
the condition and guarded edges. Validate that every program field was
accounted for. This gives us a way to detect a newly added child without a
handwritten `children()` method on every node. Leave ordinary strings inert.

Reuse those edges for scope checking, stream retention, effects, notebook
eligibility and review. Remove substring searches in [`ShellVariables`](../../crates/shell/src/shell_variables.rs).
Keep three identities distinct. A syntax node says where the user wrote a
call. A plan node says what it depends on. One node in a row body can produce
many invocation attempts, even when every row has the same value.

Track each variable binding by lexical frame and version. With a complete
workspace snapshot, reject definitely missing reads before effects. Report a
name defined on only some paths as conditional. Prove the path, require a
guard or defer the read explicitly. With no workspace snapshot, distinguish
an unresolved external name from a known missing one. Check both branches
structurally, annotate their conditions and charge only the selected path.
Shadowing, unset, scope exit and joins must affect all consumers identically.

Use an explicit work stack for nested plans. Record data, control and ordering
dependencies, including writes, grant use and stream consumption. Preserve
statement order and existing bounded row parallelism. Do not introduce a
general scheduler. Bound parse depth, expanded nodes, bytes and work even
with an iterative executor.

### Make the command own its pipeline behavior

Extend the existing [pipeline planner](../../crates/shell/src/pipeline_planner.rs)
and [CLI input contract](../../crates/app/src/cli_pipeline_input.rs). A command
selects a typed behavior from its arguments. The shell applies that behavior
to both predicted and concrete values. Keep [operation effects and child
subspaces](../../crates/execution/src/operation.rs) on the operation. The
shell refers to that declaration when constructing its invocation.

| Command or construct | Contract the shell applies |
| --- | --- |
| `run-as agent` | Pass input to the required block. Restrict its caller through the last statement and return its output. |
| `var set name` | Store and return the same value. Preserve the producer and the restrictions on the stored copy. An explicit JSON value is a separate input case. |
| `hide` | Tighten disclosure and forward the same value. Hiding alone is lazy. A later consumer still needs permission to read. |
| `count` on a live stream | Acquire the required read and subscription rights before reading. Produce a scalar with the applicable disclosure constraints. |
| Command with a piped parameter | Bind to the declared typed field. Check conflicts with explicit arguments, then authorize the exact bound request. |
| Shape inspection | Read schema information. Represent skipped producers as inspection dependencies so they cannot run or consume a grant. |

#### Binding a pipe, a variable or a draft

Use two reflected parts for a call, its typed arguments and the command's
declared pipeline operand. Sometimes the operand supplies a missing field.
Sometimes it is the collection, stream or control target on which the command
operates. Sometimes it passes through untouched. A positional convention
cannot distinguish these cases.

For `azdo org show --require-tenant` the pipe can fill `organization`.
The explicit `require_tenant` flag keeps its own origin. Bind the incoming
value to its declared field once. Derive the canonical request, field
provenance and review view from that binding. The [binding path](../../crates/shell/src/shell_stage_command.rs)
now assigns the typed operand and derives the review directly.
Keep that formatting available for copyable commands, outside admission.

Use the same typed assignment when the source is a literal, a variable,
a field in a partial object or a previous node's output. Preserve the source
path, value revision and restrictions. Reject conflicting sources. Reserve
an explicit `bind` syntax for a real ambiguity between multiple eligible
fields. An external PowerShell pipeline would need a decoding contract at
the process boundary. Piped text cannot recreate a live capability.

Have the shell perform the selected forwarding, storage, read or
materialization. A second handwritten runtime match could still contradict
a perfect declaration. For custom transforms require a typed implementation
and validate its result against the plan.
Reject missing, duplicate or mismatched contracts at registration.

### Bind authority to each use

A planned call owns its typed arguments and binding instructions. A bound call
owns the concrete operands, effective principal, resolved targets and derived
authorization requirements. Expose a read-only review projection. Keep the
constructor private so callers cannot supply an independent approval record.
Only admission can turn a bound call into an executable one. Consume that
admission once. A serialized review can never recreate it.

For example, `azdo org show` can take a piped organization. The plan may
know the field and its type before it knows which organization. If obtaining
the input requires a read, admit that read under the effective caller. Bind
the canonical organization and evaluate the concrete command before catalogue
access. A denial blocks the lookup. The earlier read still belongs in the
history. A deferred check cannot promise an effect-free pipeline.

The host authenticates the initiator. Record the effective principal and
delegation chain separately from the UI surface and output destination. A
nested program inherits the parent's effective authority, restrictions, scope,
cancellation, budget and disclosure ceiling. A child may narrow authority.
Only the host can establish a new root. Capture the derived scope with deferred
or queued work so it cannot resume as whichever caller later drains the queue.

#### Permission to receive an operand

In `A | B | C`, make the use of A's output by B addressable. Describe the
producer occurrence and output path, the consuming occurrence and input
path, and the action B intends to perform. An ordinary temporary can use
those addresses for the life of the plan. Only a value that outlives the
run or needs independently managed access needs a stable resource identity.

Consider a human stream piped through `run-as agent { count }`. The notebook
initiated the work. The agent is the caller for `count`. The stream retains
its human owner. The notebook is the result destination. Check the agent's
right to run `count` and to read and subscribe to that particular stream for
that use. On success the stream owner opens a cursor for this consumer.
The consumer gets no cancellation authority. Switching the final stage to
`cancel` requires control and should never open a cursor.

The same check matters for data without handles. Permission to read a value
locally and permission to send messages do not together authorize sending
that value in a message. A rule must be able to match the input's origin
and the destination together. This relation survives an intermediate
assignment, projection or conversion to text.

For every argument and pipeline operand, collect resource references recursively
through records, variants, collections, projections, variable bindings and
delayed producers. Retain the union of required checks, intersect the allowed
uses and carry the most restrictive applicable disclosure. Keep alternatives
at a branch join. Inspect each possibility and admit the concrete path.
A queued transform preserves its source. Materialization may release a live
lease but must retain the source restrictions and a non-owning receipt.

Separate permission to use data from permission to show it to a model. A
trusted transform can use hidden input only under its declared rights.
Preserve field restrictions, control dependencies and the existing rule for
counts after hidden predicates. Check errors, previews, logs, history and
generated code as disclosure channels. Expose only policy-approved summaries.
Explicitly authorize any release of protected data.

[CliOutput](../../crates/app/src/output/cli_output.rs) and the registry
return an inert [LiveHandleRef](../../crates/execution/src/live_handle_ref.rs).
The resource
owner resolves identity and generation, checks authority and issues the
narrow operation allowed. For example, a [subscription](../../crates/shell/src/shell_stream/stream_subscription.rs)
should open one cursor. Cancellation requires a separate control right.
Keep teardown with the owner. A history receipt can do neither.

## Policy and review

### Keep the questions distinct

The local TPBAC draft (`paper/main.typ`, “action invocation attempt”, “action
invocation attempt result” and “Impersonation”) separates an immutable request
for a decision from the result and from performing the action. It describes
a binary terminal outcome with default denial. CT can add an interactive
review step while keeping execution closed until every check passes.

| Question | Proposed representation |
| --- | --- |
| What might run? | A plan node, with unresolved inputs and source location. No rights. |
| What exactly is being judged? | An immutable attempt ID bound to one occurrence, initiator, effective principal, scope, action, canonical arguments, input identities and versions, target generations and relevant constraints. |
| What does one matching rule contribute? | Permit, require review or deny. A non-match contributes Abstain. An unknown match stays unresolved. |
| What did evaluation find? | A result with its own ID, attempt ID, policy revision, matched rules, unmet requirements and reasons. Re-evaluation appends a result. |
| What can the reviewer submit? | Permit or deny this attempt, with an optional, explicitly scoped change to future policy. Only a permit has disclosure options. Only a denial has a continuation choice. |
| What ran? | An admission and an execution receipt, recorded separately from the evaluation. |

The current [one-call preset](../../crates/execution/src/review_response_draft.rs)
uses a tool-call or cell-run scope with a use limit of one. That expresses
a budget. A review transaction ID deduplicates submission. Neither alone
identifies a particular row within the run. Suppose two identical rows are
waiting. Approve row two, then let row one reach admission first. Only row
two may proceed.

A preview can evaluate a concrete hypothetical attempt but cannot produce
authority. A run creates its own attempt. Two identical rows have different
attempt IDs. Resuming an unchanged, waiting row keeps its ID. A new invocation,
changed binding or changed target requires a new attempt. Track policy changes
by evaluation revision and invalidate stale answers.

### One rule evaluator

The [decision type](../../crates/execution/src/operation_authorization_decision.rs)
already has four variants. The [saved-rule builder](../../crates/shell/src/shell_rule_expression.rs)
now emits `require-review` for `Ask`. The [rule evaluator](../../crates/shell/src/shell_rule_engine.rs)
retains abstention for old empty branches. Requiring review is a distinct
contribution with higher priority than a reusable permit.

Combine matching rules **per requirement**, across profiles, saved rules and
logged grants, independently of iteration order.

1. **Deny** blocks that use even with a fresh approval.
2. **Require review** overrides automatic and reusable permits. A fresh
   answer from an authorized reviewer satisfies this requirement for this
   attempt and policy revision only. Recheck all vetoes before dispatch.
3. **Permit** satisfies only the covered action, scope, arguments and rights.
4. **Abstain** contributes nothing. If all sources abstain on a required
   agent permission, request review by default. With no reviewer available,
   leave the action unexecuted.

For example, a saved allow for listing groups plus an explicit Ask for
account A prompts on every matching attempt. Adding a denial for tenant B
blocks A in B without prompting. Removing the explicit Ask lets the saved
allow apply outside B. With no matching rules, the same prompt may appear
for a different reason. Show that reason.

Execution requires the command **and** each applicable resource and input
use. A broad command permit cannot fill a missing subscription right.
Releasing output to a model needs its own decision, even if the operation
ran. Keep structural failures such as revocation,
self-approval and missing mandatory policy fail-closed. A policy error or
unbound field must never quietly become a non-match that enables a permit.

### One policy for all callers

Give humans and agents the same command catalogue and CLI equivalents for
the domain operations exposed by egui. A missing notebook or an unavailable
input is a precondition failure. It says nothing about the caller's authority.
Bind the principal at the host and take the surface from the actual route.
A button click, a command string or a persisted draft cannot select a more
powerful principal. Preserve the one-way restriction of `run-as agent`.

Put ordinary human defaults in the baseline policy. An agent without a
matching grant normally needs review. Both remain subject to mandatory
constraints, including [demo account scope](../../crates/execution/src/cloud_terrastodon_executor.rs).
No permit can add a tenant outside that scope. Load and verify the required
baseline before admitting work. A missing baseline cannot imply trust.

Use the same evaluator for reading a cell, granting access to it, creating a
principal, answering a review, editing a rule and releasing output. Each
operation declares its action and typed operands. A rule can authorize a
coordinator to assign a specific right to one worker without authorizing
the coordinator to use it. The allowed recipient, scope, rights and ability
to delegate again are constraints on the requested assignment. This needs
no second permission engine or special `is_admin` path.

Judge policy changes against the policy **before** the change. Validate the
requested grant against the issuer's delegatable authority. A proposed rule
cannot authorize its own creation. Enforce authenticated identity, bounded
delegation, revocation and protection against self-approval at admission.
When review would cycle or no eligible reviewer exists, leave the request
unexecuted and explain why. Keep the existing runtime guards until parity
is demonstrated.

Two possible uses of command group metadata have different consequences.
A policy may require an explicit grant for a tagged group. The ordinary
evaluator must then explain which grant covers the request. A configuration
check may also warn that nobody can review requests or repair policy.
That warning changes no permissions. Neither case needs a separate dispatch
path for an administrative command.

### One structured rule

Make the rule inspectable as Facet data. A rule describes when it applies
and has exactly one outcome. Keep a stable rule ID and immutable revisions.
The following describes the relationships between fields, without prescribing
a wire format.

```text
Rule          = selector + argument matcher + validity + use budget + outcome
Selector      = principals + commands + action + target scope
Commands      = Any | Only(nonempty set of canonical operation IDs)
Validity      = interval AND calendar condition
Interval      = Always | During(start inclusive, end exclusive)
Calendar      = AnyTime | Weekdays(nonempty set, time zone)
UseBudget     = Unlimited | Limited(positive count)
Outcome       = Permit(granted rights) | RequireReview | Deny(reason)
```

A singleton set covers one command. Resolve aliases to the same identity.
Keep `Any` explicit and independent of principal, scope and action. Include
new operations when finding candidates for `Any`. A match still needs to
satisfy the approved action subspace snapshot before a grant can cover it.
Index exact IDs and include wildcard candidates. Finding candidate rules
must require no command execution.

Extend the [structural matcher](../../crates/execution/src/operation_authorization_argument_match.rs)
for all three outcomes. Resolve nested paths against the selected schemas.
Support exact arguments, partial field matches and explicit exceptions.
A tenant shared across several commands needs a declared, canonical tenant
identity. An unrelated argument named `tenant` cannot stand in for it.
Reject incompatible selectors when authored. Distinguish omission, null,
hidden, unresolved and wrong-type values. Preserve constraints on the pipe,
the bound fields and their origins. Compare resolved identities after aliases
and defaults. Include scope broadening in the review.

A rule that does not apply contributes **Abstain**. A missing fact at
preflight yields **Deferred** until it can be bound or the check rejected.
A broken matcher or unavailable mandatory policy blocks admission. Neither
a pending check nor an error is a fourth outcome an author can save.

#### Combine time and uses

The existing [permit details](../../crates/execution/src/operation_authorization_permit_details.rs)
already carry `granted_at`, `grant_timespan` and `max_uses` together.
Preserve that meaning and the existing UTC expiry calculation on import.
Give a new rule one validity field and one use budget. Both must allow the
attempt. A list of arbitrary constraints would allow two competing counters.

For **one use within the next eight hours**, set the interval to
`[issued, issued + 8 elapsed hours)` and the budget to one. Either of two
selected commands can spend it. At the end instant or after the first use,
this rule abstains. Other grants and the default review path still apply.
An absolute prohibition outside the window requires an independent constraint.
Job timeouts, whether a rule survives restart and retention of audit evidence
are separate decisions.

Start with intervals. If weekdays are needed, test the supplied instant in
the rule's named zone. Monday, Wednesday or Friday selects any of those days
**within** the interval. Midnight and a new window do not replenish the
budget.

**Open question for schedules.** Should a condition on time select when
a rule applies or which decision it contributes? Start with a Boolean so
each rule still has one visible outcome. For example, a weekday permit
abstains on weekends. If review must override other permits on weekends,
add a weekend rule with an explicit review requirement.

The alternative is a function of time that returns Permit, RequireReview,
Deny or Abstain. Revisit it if several time windows need different decisions
under one shared budget. First specify which decisions spend a use and how
the editor and history explain the result. In either design, supply the
instant and zone explicitly. Keep command selection and argument matching
in structured fields. Evaluating a schedule must never invoke the shell.

At final admission, recheck the bound request, policy revision, revocation,
time and remaining uses. Reserve the necessary permits atomically and record
the attempt against the selected budgets. One shared budget is charged once
per admitted occurrence, even when it covers several requirements. An index
entry, alias, restart or edit must never silently mint another use. Record
which rule paid. Inspection, waiting, rejection and idempotent retries spend
nothing. A dispatched attempt that fails still used its permission.

Initially offer limited uses for permits. Select sufficient logged grants in reverse
append order and stop as soon as coverage is complete. A future “deny
the next two” would count a winning denial once per real attempt. A review
requirement needs its own definition of a use. Keep unsupported combinations
out of the validated rule until those semantics are settled.

#### Preserve existing policies

Today [rule definitions](../../crates/shell/src/agent_rule_definition.rs)
contain built-in and user shell expressions, plus inert legacy notes. A
structured authoring format changes the [v2 rule contract](authorization-engine-v2-spec.md).
Compare equivalent fixtures under both representations before changing the
active format. Preserve rule IDs, revisions, disabled state, original evidence,
revocations, consumption and the distinction between an empty branch and
an explicit review requirement. Keep the [registration default](../../crates/registry/src/agent_command_registration.rs)
`ask_by_default` as a fallback. Promoting it to an explicit requirement
would unexpectedly override existing permits.

Only convert an expression when its meaning is established. Keep other active
expressions in the existing restricted evaluator behind the same decision
interface until reviewed. Include them as possible matches if the index
cannot narrow them. Never skip a possible veto. Keep legacy notes inert.
If effective policy cannot be preserved, block the cutover and report the
affected rules. Remove compatibility evaluation only after those rules have
an equivalent or explicitly reviewed replacement.

### One submission operation

Separate a decision on **this attempt** from editing a **standing rule**.

```text
ReviewAnswer = Permit(disclosure choice) | Deny(reason, continuation)
Submission   = pending attempt + review answer + optional rule edit
```

Derive `One call` from the waiting attempt. A reviewer may deny it and save
a matching denial, or permit it while requiring review next time. A durable
answer never becomes a reusable grant by surviving restart. A fresh answer
satisfies the pending review once, including an explicit requirement to ask.
A newly matching veto still wins. The host binds the attempt, reviewer and
revision. It checks authority to answer and to edit policy independently.
A generic Facet editor can construct a draft. Only the checked operation can
apply it. Use one Submit action.

Chat, notebook and CLI should submit a typed draft to one operation. Verify
reviewer authority and revision, validate the entire batch, combine responses,
persist idempotently and notify the waiting job. Within one batch, a denial
prevents issuing its permits and Stop dominates Continue regardless of order.
Keep reasons per attempt. Specify recovery if policy, log and notification
writes are interrupted. A retry with the same transaction ID must not issue
more grants. Never silently approve by dismissing the dialog.

Offer the same rule list and proposed-edit preview from preflight, the
pending dialog and history. Show the governing rules and any overridden
matches. Keep “what decided it then” separate from “what would happen now”.
A historical attempt can seed a rule for future calls. It cannot receive
a new answer or rerun the command. If redaction removed a required fact,
report that limit. Require an explicit save.

For the reported clipping, check the [rule table](../../crates/ui_egui/src/agent_chat/agent_chat_rule_reviews.rs)
and [active permits menu](../../crates/ui_egui/src/agent_chat/agent_chat_composer.rs)
with long text and a narrow pane. Keep a dedicated actions column visible,
let descriptions resize and truncate, and provide an accessible overflow
action when narrow.
The resize regression in step 5C exercises the legacy rule action.

## Restricted inventory

### Subscription limits on visible rows

The [resource group](../../crates/azure_types/src/azure_resource_group.rs)
has a display name for the subscription. Its [typed resource ID](../../crates/azure_types/src/azure_resource_group_id.rs)
contains the subscription ID and can serialize as a single string.
Use the authenticated source's typed `id.subscription_id` for this check.
An editable label or a field with a similar name supplies no evidence.
The restricted reader recognizes this semantic path in a direct `where`.
This does not alter how a general shell pipeline serializes resource IDs.

Today [`where`](../../crates/shell/src/where_command.rs) can parse a
[value predicate](../../crates/shell/src/shell_row_value_expression.rs)
or a row program. Planning validates references and computes a shape.
Two lists with the same shape can come from different subscriptions.
The restricted host uses the following analysis.

1. **Bound the read.** First admit the source's actual read scope. A
   tenant-wide source gives no useful upper bound on visible subscriptions.
   Allow the broad intermediate only inside a trusted operation authorized
   to handle it. No user callback, ordinary downstream command or preview
   may observe that intermediate by virtue of the source permit.
2. **Narrow the bound.** Start with equality on the original typed ID and
   a known canonical value. A later extension could admit membership in a
   known set. Intersect bounds for conjunctions. Union possible results
   across alternative paths. An unbounded alternative keeps the union
   unbounded. Analyze the bound expression once and execute the same
   predicate. Never execute a row program to find out what it might reveal.
3. **Check the recipient.** Every possible output subscription must fall
   within the recipient's allowed set. Without proof, withhold release and
   explain the missing restriction before dispatch if visible output was
   required. A permitted private use may still proceed. A successful proof
   discharges only this row constraint. It cannot lower `Hidden`, bypass
   `disclose` or grant access to other fields.
4. **Enforce the release.** Verify each actual row's original ID against
   the proven bound and current policy before any recipient sees it,
   including the first page and cache hits. Fail closed on missing identity,
   changed bindings or revocation. Apply the same check to later retrieval
   from a variable, notebook, history, export or tool result. Preserve
   restrictions even when a projection drops the ID.

Membership alone cannot establish what a recipient can infer. Taking the
first ten rows before filtering can change which allowed rows survive.
Counting the original collection can reveal how many were excluded. Treat
ordering, limits, joins, aggregates, diagnostics and row-dependent effects
before filtering as potential disclosures. For this first version require
the trusted filter before those operations. Reject a proof through arbitrary
code, a rewritten ID or an unsupported transformation. The existing exception
for counts on unfiltered hidden collections cannot satisfy this stricter rule.

Use two offline datasets identical except for forbidden rows. Given the
same allowed rows, require identical recipient-visible rows, counts, errors,
previews and history. Check that a malformed or unexpected row never enters
those channels. This test covers observable content. Timing remains outside
the claim.

## Deferred design cases

### Evaluating CT source with `exec`

Treat `exec` as a way to introduce a child CT program. The key restriction
for a first version is **the exact source must be available before this
submission performs any command effects**. Being known, being a literal and
being authorized as instructions are three different facts.

| Source | Proposed behavior |
| --- | --- |
| A literal CT expression | Parse at preparation, retain its source span, and plan its children. |
| A permitted, immutable string from an earlier cell or tool call | Pin the precise value and version, keep its provenance and require permission to use it as code. No retyping. |
| Joining two known strings | Allow a bounded, deterministic operation explicitly supported by the planner. An empty effects list alone is insufficient. |
| A same-run file read, service response, stream, unknown branch result or runtime row | Reject the submission before executing its prefix. Materialize the value in a separate submission first. |
| A hidden value, inaccessible output or display-only preview | Reject it as source. Parsing, errors and action selection could reveal the content. |

The boundary is the submission being planned, such as one notebook cell
run or one agent tool call. The closing brace ends the current `run-as` scope
within the same submission. The way the string reaches `exec` is secondary.
An eligible frozen string may arrive through a pipe. Putting a runtime read
in a variable earlier in the same submission cannot make it eligible.

A prior snapshot is unusable if a possible intervening write changes what
the reference denotes. Read only authorized snapshot data. An untrusted
string remains untrusted across cells. A literal-only policy must inspect
the original syntax and origin even when a variable folds to the same bytes.

For example, suppose a tool returns source containing a destructive command
with a quoted path. Parsing that source makes the path look literal inside
the child program. Preserve the origin of the enclosing source too. A rule
requiring a literal written in the original submission must reject that
case. Even a literal typed by an agent proves only its syntactic form.
Requiring a human to confirm the exact target is a separate constraint.

For example, in the proposed `run-as agent { exec 'echo hi; echo again' }`
both child statements inherit agent authority. Check admission to evaluate
the source and each child independently. A permit on `exec` gives no blanket
permission to its contents. Show the exact authorized expansion for review,
bind it to the plan and execute that same plan. Reject stale inputs and
cyclic or oversized expansion. Never send text to an OS shell, splice row
values into syntax, or add an escape from the restricted rule language.
[`ShellToolResults`](../../crates/shell/src/shell_tool_results.rs) already
stores conversation-local receipts. A receipt cannot resurrect a live lease.

Defer runtime-generated programs. If needed later, suspend after an admitted
producer, retain the exact continuation and bind the new child plan under
the same caller. Resume only after fresh checks, without replaying earlier
effects. A cancelled or expired continuation cannot restart work. Existing
[notebook waits](../../crates/ui_egui/src/notebook_cell/notebook_authorization_policy.rs)
and chat bindings provide examples for today's late-bound **data**.

### Roles, resources and handles

Start with [caller identities](../../crates/execution/src/caller_principal.rs),
[resource descriptors](../../crates/execution/src/resource_descriptor.rs)
and [rights](../../crates/execution/src/resource_capability_right.rs).
[`KeyVault::can_list_secrets`](../../crates/azure_types/src/key_vault_access.rs)
already filters [assignments](../../crates/azure_types/src/role_definitions_and_assignments.rs)
by principal, scope and required action. It explicitly omits transitive group
membership. Reuse that reasoning. Azure identifiers, path rules and wildcard
matching need no place in a notebook. An exclusion within one role removes
that grant's coverage. An explicit policy denial vetoes other grants too.

Give each independently managed object a stable resource ID and revision. Record its
creator as history. A creation policy can issue an initial owner assignment
atomically with creation. Other assignments can change independently. Use
roles as named sets of actions. Bind them to principals at typed scopes with
explicit inheritance. Keep the command's parameter constraints in the same
evaluator. Avoid creating a synthetic tenant or a principal per handle.

Keep operation identity and resource action distinct. For example, a
proposed `ct/notebooks/cells/execute` action applies to a particular cell
revision whether invoked from the notebook, CLI or an enclosing run-all.
The registered operation declares which actions it exercises. Each action
can be constrained by the operation, its parameters and the actual target.
A run-all must check each selected cell. No permission follows from the
spelling of a command or from a generic `Read` effect.

| Scope | Independently grantable actions |
| --- | --- |
| Notebook and cell | Discover a notebook, list cells, read source, execute a pinned cell revision, read output, edit source. |
| Conversation and message | Discover a chat, read a particular message, append a message, disclose content to a model. |
| Object and field | Inspect shape, read a field, bind a value, finalize a revision, remove the object. |
| Stream or job | Inspect metadata, subscribe, snapshot, cancel, revoke or delegate specific rights. |

For example, grant three chat principals execution on one cell, and only one
of those read access to its output. The other seven chats get neither right
from knowing the notebook ID. Executing without reading source needs a
pinned revision, the caller's own command permissions and protected errors
and history. Editing a cell cannot silently change what another user approved.

A handle can refer to a resource or carry an attenuated right to use it.
Make those different types. An assignment is an [ordinary authorized
operation](#one-policy-for-all-callers). Record its parent, target,
audience, allowed actions, expiry and any budget. A grant of read access
alone provides no right to create another assignment or spawn a child.
Reject cycles and transfers back to a delegate-only issuer. Bound child
use by the parent's remaining budget and validity. Revocation invalidates
descendants. Define cancellation of already admitted
work separately from denying new admissions.

For example, a coordinator may assign a worker the right to read one cell
output while lacking that right itself. If the worker automatically returns
the contents to the coordinator, the separation has failed. Authorize the
return channel too. Test returning a permitted status and withholding the
payload, even when the coordinator started the worker.

### Partial Facet values

The Ratatui explorer already has [field bindings](../../crates/ui_ratatui/src/object_explorer/field_binding.rs)
for unset, default, owned, cloned, moved, borrowed and pending inputs.
[`ValueBuilder::is_complete`](../../crates/ui_ratatui/src/object_explorer/value_builder.rs)
checks resolution. Materialization can still fail. [`ValueAddress`](../../crates/ui_ratatui/src/object_explorer/value_address.rs)
distinguishes a root from a field, index or key.

Use this model for incomplete typed arguments and review drafts. Expose
missing fields and permit edits on a draft revision. Automatically attempt
validated construction once complete, with an explicit commit where moving
or borrowing has consequences. Only a validated, pinned revision can become
a bound call. Editing creates a new revision and invalidates old approval.
Keep object rights outside the user's struct. Track each field's provenance
through binding. A generic editor may build a response, but only the review
operation can submit it. Extract shared code once a second consumer proves
the overlap. Keep the shell independent of Ratatui and egui.

For an object under construction, authorize creation at the workspace scope,
then bind field edits to the instance ID and revision. Granting the creator
editing rights need not grant invocation, removal of other objects or
delegation. A completeness query can be a pure view of the draft. A fully
populated request can still be invalid or unauthorized. In particular,
finishing a review form must never count as pressing Submit.

## Refactor sequence and evidence

Use the [batch index](#pick-a-review-batch) for dependencies. Keep the IDs
stable. After each batch, record the changed contract, removed decision
points, commands run, observed results and remaining gaps under its heading.
The checks below are for implementation. Use synthetic identities, an
isolated rule store and a controllable clock. Observe service dispatch and
model delivery at existing test boundaries. Confirm each test's setup first.
Running a test filter that selects zero tests establishes nothing.

### Step 0 (Trace the paths and identify conflicting owners)

- [x] Inspected the working tree, the TPBAC draft, the Azure evaluator, the
  object explorer and TeamyStyle. The [disagreements](#where-two-paths-can-disagree)
  were the starting hypotheses. Step 1 records the runtime evidence.

### Step 1 (Observe the first read)

- [x] Extend the [stream fixtures](../../crates/shell/src/shell_run_as.rs).
  Compare `$heard | var set copy | run-as agent { count }` and
  `$heard | hide | run-as agent { count }` with a direct pipe. Repeat with a
  queued filter. Record the actor, producer ID, generation, requested rights,
  cursor opens, actual reads, output restrictions and remaining uses.
- [x] For each case inspect, reject, then allow with fresh fixtures. Inspection
  spends nothing. Rejection must identify the intended check and leave the
  producer unread. A permitted consumer reads under the expected authority.
  Observe the producer independently of the planner. Explain any discrepancy
  with the source findings before changing semantics.

**Observed offline.** The initial eight-case test failed in four cases.
Direct pipes and bare `echo` asked and opened no cursor. For `var set` the
preview lost the producer and predicted Permit. Dispatch rejected the direct
read but drained a queued `limit 1` as the human. Both `hide` previews asked
for Read and Subscribe while dispatch opened the cursor as the human. A
test observer beside the actual history cursor identified the reader.
After the change, `cargo test --offline --locked -p cloud_terrastodon_shell
--lib run_as_first_read_is_the_authorized_consumer` passed. It checks the
full producer descriptor, hidden inputs, zero opens on refusal and one
agent cursor reading a row per fresh one-use grant. Preview spends no use.

### Step 2A (Declare input behavior once)

- [x] Make the [typed pipeline contract](#make-the-command-own-its-pipeline-behavior)
  drive prediction, retention and runtime behavior for `var set`, `hide`,
  bare `echo` and `run-as agent`. Preserve the stored copy and delayed
  source. Tighten disclosure lazily for `hide`. Exercise explicit JSON and
  explicit echo arguments as counterexamples to forwarding.
- [x] Remove independent command classifications from preflight and stream
  consumption for these cases. Verify a new test command can forward by
  declaration alone. A missing or contradictory contract must fail before
  dispatch. Keep 1 and 2A together for review.

```powershell
cargo test -p cloud_terrastodon_shell --lib shell_run_as::tests
cargo test -p cloud_terrastodon_shell --lib preflight
```

**Evidence.** The eight first-read cases and the explicit-replacement
test passed. [PipelineBehavior](../../crates/shell/src/pipeline_behavior.rs)
exhaustively classifies the typed command. A forwarder selects an action
that owns both provenance and application. Queued assignments save only
the admitted materialization. An untransformed assignment retains a live
reference and requires independent admission on its next use.

### Step 2B (Bind the declared field)

- [x] Migrate [typed operand binding](#binding-a-pipe-a-variable-or-a-draft)
  to a single assignment that records its destination. Extend the piped
  organization test to include `--require-tenant`. Only `organization`
  inherits the pipe's origin. Verify explicit conflicts fail before lookup.
- [x] Preserve provider binding and inspection-only rewrites. Compare the
  bound request with the review projection and the request observed at the
  service substitute. No command-line round trip may change the binding.

```powershell
cargo test -p cloud_terrastodon_shell --lib a_piped_organization_is_bound_and_reviewed_before_catalogue_access
```

**Evidence.** The offline organization fixture with `--require-tenant`
passed. The leaf declares the destination field, expected shape and
operand decoder. The shell marks only the declared field and derives the
review from the mutated leaf. A conflicting explicit input fails before
catalogue access. The provider adapter shares this binding path.

### Step 2C (Bind the review to the call)

- [x] Replace ordered command and review arrays with a planned call that
  owns the binding and derives its review. Migrate remaining command
  families and [chat resume](../../crates/shell/src/agent_chat/chat_binding.rs).
  Remove the positional pairing and obsolete fallback classifiers.
- [x] Try to swap reviews on two commands with the same shape. The public
  API must prevent construction of that pair. A changed target, caller or
  binding on resume invalidates approval. Repeating an unchanged submission
  cannot dispatch twice. Check both fresh calls and suspended calls.

**Evidence.** [PreparedShellCall](../../crates/shell/src/prepared_shell_call.rs)
keeps the command and its review private. Chat recovery restores the typed
operand and compares caller, operation, arguments, resource and effect
metadata before continuing. The isolated chat restart test passed without
replaying the prefix. An older incomplete binding without an encoded
operand requires a new review.

### Step 3 (Plan every executable child)

- [x] Lower conditionals, row expressions and templates to the [same plan
  edges](#parse-once-and-retain-structure). Use them for lexical scope,
  caller changes, permission preview, retention and notebook eligibility.
  Remove independent reparsing and text searches for executable children.
- [x] Test missing commands and variables, branch-local definitions,
  quoted command text, repeated switches, cancellation and restoration on
  error. A new executable child must be accounted for. Only the selected
  branch may spend grants. A reachable switch prevents automatic play.
  Deep input must fail within the planner's limits without overflowing.
- [x] Put an observable write before a later unconditional step that
  requires a known missing input. Choose an input the write cannot create.
  Reject before that write. Supply the input and verify the write occurs
  exactly once. Repeat with an input available only through a protected
  read. Preview must identify the dependency without performing the read.
  Record which effects, if any, must precede the remaining check.

```powershell
cargo test -p cloud_terrastodon_shell --lib scope_tests
cargo test -p cloud_terrastodon_shell --lib shell_row_pipeline
cargo test -p cloud_terrastodon_ui_egui --lib run_as
```

**Evidence.** [ShellChildren](../../crates/shell/src/shell_children.rs)
retains the condition, arms, row program or tokenized template. Scope,
retention, preflight and notebook eligibility visit those edges. The
executor binds dynamic row arguments when a row exists. The scope fixture
observed zero writes with a missing dependency and one with it supplied.
Tests cover nested switches, literal text, lexical restoration, depth
rejection and a hidden predicate. An unselected stream arm opened no
cursor. A protected read that supplies a binding is admitted independently.
It must finish before checking the resulting concrete arguments.

### Step 4 (Enforce access at the resource owner)

- [x] Close raw handle and caller replacement paths. Require the owner to
  admit [each use](#permission-to-receive-an-operand), including references
  nested in arguments, variants, collections, variables and queued work.
  Recheck the actual resource generation immediately before access.
- [x] A receipt cannot perform live operations. A reader cannot cancel the
  producer. Verify hidden predicates, stale generations, copied receipts,
  revocation and cancellation before the first read. Check rejected cases at
  the underlying cursor or control operation.

```powershell
cargo test -p cloud_terrastodon_execution --test operation_authorization_tests
cargo test -p cloud_terrastodon_shell --lib scope_tests
cargo test -p cloud_terrastodon_shell --lib shell_run_as::tests
```

**Evidence.** Five executor integration tests passed with
`cargo test --offline --locked -p cloud_terrastodon_execution --test operation_authorization_tests`.
The shell run above included nested leases, owner revocation, copied
receipts, file leases and the first-read tests. The output and registry
expose an inert reference. The file renderer and stream cursor hold the
private producer and check the registered lease before use. The same
provenance walk includes nested fields and resources. The cancellation
fixture cancels a prepared pipeline before dispatch and checks zero opens.
A queued terminal forwarder drains as its effective caller. An agent
without a private workspace cannot save a variable in the human workspace.

### Step 5A (Define and index structured rules)

- [x] Prototype the [rule model](#one-structured-rule) and its Facet
  representation offline. Compare indexed candidates with a full scan
  for any, one and multiple commands, aliases and nested matches. Reject
  an empty selection, incompatible paths, invalid intervals, zero limits
  and duplicate budget fields. Cover the same cases for each outcome.
- [x] Round-trip representative synthetic revisions and exercise the
  [migration](#preserve-existing-policies), including unconvertible
  expressions, inactive notes and previously spent grants. Document the
  proposed v2 changes and the rollback path before switching persistence.
  This batch can finish with the existing on-disk format untouched.

**Evidence.** [StructuredRuleIndex](../../crates/shell/src/structured_rule_index.rs)
checks selectors and field paths against registered schemas and compares
canonical operations after alias resolution. Fixtures compare the index to
a full scan for all three outcomes, exercise typed nested values, and
reject malformed intervals and budgets. For this offline exchange only,
decoding requires exact Facet round-trip bytes to reject duplicate keys.
Unknown expressions remain active in the existing evaluator. Inactive
notes and revisions survive the round trip. The index creates no grants
and cannot reset existing counters. See [rollback](authorization-engine-v2-spec.md#4-schema-evolution-and-backward-compatibility).

### Step 5B (Evaluate and charge once)

- [x] Apply [precedence](#one-rule-evaluator) per requirement. Permute
  overlapping rules. Verify a deny wins without a prompt, explicit review
  beats a reusable permit and abstention falls back only at the end.
  Deferred inputs and evaluation errors cannot unlock a permit.
- [x] Approve row two of two identical rows, then try to run row one.
  Row one must still wait. Check changed policy while waiting, a newly
  matched denial, reviewer identity and an unchanged resume without a
  second prompt. An answer for one attempt cannot satisfy the next.
- [x] Test [one use within eight hours](#combine-time-and-uses) at the
  start, just before expiry and exactly at expiry. Race two selected
  commands for the same final use. Observe one admission, no partial
  charges on failure, and no reset across restart or retry. Record a
  deterministic choice for overlapping sufficient grants. Keep schedules
  and counted denials out of this batch.

**Evidence.** [ShellRuleEngine](../../crates/shell/src/shell_rule_engine.rs)
resolves rule decisions and the decision log before applying defaults.
The permutation test admits the second identical request only with its
authenticated one-use answer. Select `One call` for explicit review.
A reusable grant alone cannot answer it. A matching deny still vetoes it.
Notebook jobs reload changed rules after review. The log test checks the instant
before issue, issue, the last nanosecond and expiry. Two commands race on
separate log handles for a shared budget. Exactly one wins, including
after reopening. Newest sufficient grants win in append order. Admission
rechecks the selected IDs under the log lock. Distinct stores or incompatible
selections fail before charging. The shared-budget exercise uses one permit
ID across two operation records. General multi-command rule authoring
remains in the offline index.

### Step 5C (Share review and persistence)

- [x] Route the CLI, chat and notebook through [one submission operation](#one-submission-operation).
  Preserve the `One call` preset and single Submit action. Test partial
  permit and denial rules, Stop versus Continue in either order, duplicate
  submission, interrupted writes and restart. Compare persisted events,
  consumption, notifications and continuation across adapters.
- [x] From preflight, pending review and history, explain which rules
  applied and preview an edit under today's policy without executing the
  request. Save a future rule from history without reopening the attempt.
  Reproduce the long-row issue and verify actions at narrow and wide sizes.

```powershell
cargo test -p cloud_terrastodon_shell --lib chat_runtime_review_tests
cargo test -p cloud_terrastodon_ui_egui --lib notebook_authorization_policy
```

**Evidence.** [ReviewSubmission](../../crates/shell/src/review_submission.rs)
is used by the CLI, durable chat and notebook. Tests cover both continuation
orders, suppression of partial grants, a torn final log record, replay of
an interrupted journal write, redelivery and a spent answer after restart.
The nested matcher test varies an unselected sibling for permit, explicit
review and deny. The preview test compares the CLI with an in-memory
proposal, then saves it, rechecks policy on an existing job and verifies
that the earlier history and use count did not change. The egui test
checks the action at wide, narrow and restored widths. The [CLI guide](../cli-egui-parity.md#shell-and-notebook-integration)
describes the controls.

### Step 5D (Check the same policy on every route)

- [x] Compare [ordinary and administrative actions](#one-policy-for-all-callers)
  across the CLI, egui and nested execution with the same authenticated
  inputs. Cover broad human defaults, restricted demo accounts, agents,
  unavailable reviewers and policy edits that try to authorize themselves.
  Preserve mandatory guards and explain legitimate differences in context.
- [x] Exercise the [notebook case](#the-case-to-protect) with a resolvable
  synthetic target. Denial must match the expected rule and make no service
  call. Deliberately allow the same fixture. Verify human-only delivery,
  including saved results and errors, with zero model deliveries.
- [x] Document CLI and egui parity and reconcile accepted changes with the
  [authorization spec](authorization-engine-v2-spec.md) and [review guide](track2-review-and-setup-guide.md).
  Run `./check-all.ps1` after the focused checks in an isolated development
  environment. Record any unrelated failures separately.

**Evidence.** Agent Chat and notebook use the registered command's
interactive requirement. A saved permit cannot authorize the next policy
edit by itself. The closed-reviewer test checks no rule or log change.
The reviewer tests reject self-approval, stale revisions and over-delegation.
The demo account test rejects hidden targets before the provider. The
manual notebook test observes a cell principal with no chat, checks
noninteractive preview and resumes under the initial human caller after
the statement. A selected-tenant denial wins over a permit by rule ID.
The inventory fixtures below supply typed rows and count reads and model
deliveries independently. They do not require a remote tenant or prove
remote authentication. See [verification](#verification).

Keep `exec`, named-chat simulation, general role management, subagent
delegation, calendar schedules, counted denials and a shared object editor
as design cases.
They require separate decisions. Steps 6A and 6B address the
subscription example without making it a prerequisite for `run-as agent`.

### Step 6A (Prove a bound on visible rows)

- [x] Prototype [row analysis](#subscription-limits-on-visible-rows) in
  preview only. Confirm the typed field path and comparison semantics.
  Use the following synthetic matrix. Sets describe the possible output
  of the predicate, independent of today's shell syntax.

| Source read | Possible rows after filtering | Recipient may see | Expected result |
| --- | --- | --- | --- |
| Broad read forbidden | A | A, B | Block before cache or service access. |
| Broad read allowed | Unbounded | A, B | Withhold and explain the missing bound. |
| Broad read allowed | A | A, B | Row constraint satisfied. |
| Broad read allowed | A, B | A, B | Satisfied if set membership is supported and proven. |
| Broad read allowed | A, C | A, B | Withhold even if the fixture happens to contain no C. |
| Broad read allowed | Unknown predicate or unsafe earlier transform | A, B | No proof. Withhold. |

- [x] Preview the same permitted list command twice. First explain that
  execution is allowed and the result is withheld because the planner
  cannot prove every row is in scope. Then add only a provable `where` on
  subscription A. The read decision must stay the same while the row
  constraint becomes satisfied. Neither preview may fetch any rows.
- [x] Compare predictions with a small exhaustive set of synthetic rows
  and branches. Keep the intermediate private. A successful preview alone
  cannot authorize release. Review the supported predicate subset and
  disclosure contract before 6B.

**Evidence.** [SubscriptionQuery](../../crates/shell/src/subscription_query.rs)
previews a source independently of its recipient. The unfiltered query
is withheld. Adding only `where { $_.id.subscription_id == "<canonical UUID>" }`
can satisfy the bound. The [filter](../../crates/shell/src/subscription_filter.rs)
uses typed IDs and intersects conjunctions. All ordered pairs over three
synthetic IDs were checked against every row. A branch without a bound
prevents a proof. Unknown predicates, labels, prior limits and aggregates
cannot establish a bound. The deny fixture checks the matching rule ID
and would fail on any fetch. General row programs and set membership
syntax are outside the admitted subset.

### Step 6B (Enforce release to each recipient)

- [x] After 6A, admit only the approved trusted filter. Recheck every
  release against actual identities, current policy and remaining disclosure
  restrictions. Test page boundaries, cache hits, revocation between pages,
  malformed IDs, hidden fields, aliases and projections.
- [x] Run the paired-dataset test through direct output, errors, counts,
  saved values, history and model delivery. A forbidden row must neither
  reach the recipient nor change visible results through an earlier limit,
  aggregate or callback. Document any uncovered channels before rollout.

**Evidence.** [SubscriptionRelease](../../crates/shell/src/subscription_release.rs)
keeps only filtered typed rows. Its page operation checks the actual
recipient, cancellation, current policy, bound and original IDs. Paired
datasets with excluded rows before and between visible rows produced the
same names, count, preview and model-facing refusal. Two allowed reads
produced zero model deliveries. History retrieval succeeded before
revocation and failed on the next page afterwards. Tests also cover
malformed and inconsistent identities, hidden fields, command aliases,
projection after filtering, sanitized source errors and a public stream
publisher. The reader intercepts page callbacks and refuses an ambient
stream publisher before fetching.

**Rollout limit.** The protected route buffers the read. A trusted host
must retain the sealed result and call `page` for each recipient and
retrieval, including cache hits. The tests use a retained result as the
history and cache boundary and a local recipient as the model boundary.
They establish no guarantee for ordinary inventory commands, copies a
host makes after release, raw service traces or disk artifacts, external
exports, cross-process history or timing. Those channels need independent
review before broader rollout. The caller still needs permission to read
the whole source.

## Verification

The focused run passed **128 tests** on `feature/ctmp`. The four library
targets passed 123 tests (app 1, execution 28, shell 82, egui 12). The
executor integration target passed all five. These checks used local
fixtures, temporary stores and headless egui frames. They made no calls
to live tenants or models. The filters below select the reviewed cases.
Cargo's offline flag controls dependency access. It does not isolate a
test from a service.

```powershell
cargo test --offline --locked -p cloud_terrastodon_shell `
    -p cloud_terrastodon_execution -p cloud_terrastodon_app `
    -p cloud_terrastodon_ui_egui --lib --no-fail-fast -- `
    shell_run_as::tests preflight `
    a_piped_organization_is_bound_and_reviewed_before_catalogue_access `
    chat_parity_concrete_input_review_survives_reopen_without_replaying_the_prefix `
    scope_tests shell_row_pipeline `
    stream_cell_rerun_keeps_only_input_handles `
    metadata_and_one_use_disclosure scoped_file_lease_and_unicode `
    stream_cells_filter_match chat_runtime_review_tests `
    structured_rule_index require_review_is_explicit `
    operation_authorization_decision_log::tests `
    receipt_does_not_retain_lease run_as_automatic_preview `
    notebook_authorization_policy review_response_draft_editor `
    long_legacy_rule_actions review_submission::tests `
    subscription_query::tests agent_approval_policy::tests `
    operation_authorization_argument_match::tests legacy_chat_matrix `
    strict_ask_separates_human durable_review_replays_only `
    hidden_replies_are_independent post_run_deferred_review `
    enclosing_policy_survives_join
cargo test --offline --locked -p cloud_terrastodon_execution `
    --test operation_authorization_tests
```

**Workspace exception.** With `CARGO_NET_OFFLINE=true`, `./check-all.ps1`
passed its Serde dependency check and stopped during workspace compilation
in the unchanged `examples/group-management` crate. The script did not
reach formatting or Clippy.

| File under `examples/group-management/src` | Compiler diagnostic |
| --- | --- |
| `domain/observed_principal.rs:43` | The match omits `EntraDirectoryObject::Application`. |
| `planning/desire_document_achievement_plan/try_new.rs:238` | The match omits `EntraDirectoryObjectType::Application`. |
| `tenant_preflight.rs:67` | The test catalogue initializer lacks `bmc_helix_sessions`. |

Both commands below passed with only that example excluded. Cargo emitted
six existing unused-dependency warnings in the manifests for `azure_types`,
`hcl_types`, `ui_egui` and `zombies`. No manifest or lockfile changed.

```powershell
cargo check --offline --locked --workspace --tests --examples `
    --exclude cloud-terrastodon-group-management
cargo clippy --offline --locked --workspace `
    --exclude cloud-terrastodon-group-management --all-targets --all-features -- -D warnings
```

Nightly rustfmt with `--edition 2024 --config skip_children=true --check`
passed on the 131 modified or new Rust files. `git diff --check` passed.
