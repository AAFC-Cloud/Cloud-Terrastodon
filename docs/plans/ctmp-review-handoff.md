# Reviewing feature/ctmp before merge

**Checkpoint on 2026-12-18** · [Shell plan](shell-planning-and-authorization.md) · [Setup and isolated tests](track2-review-and-setup-guide.md#isolated-shell-authorization-checks) · [Design questions](teamystyle-review-proposal.md)

Continue development on `feature/ctmp`. The implementation checkpoint is
`363835025b43e5361406c4ceecef67eec8ea4741`. Its parent is `01d948dc`.
Keep the branch under review until a human has read the changes and
resolved the findings below. The checklist in the shell plan records
implementation work. Human review is still pending.

## Start on the other machine

Check for local edits before switching. Preserve any local work. With a
clean checkout, update the remote refs and fast-forward the feature branch.

```powershell
git status --short --branch
git fetch origin
git switch feature/ctmp
git merge --ff-only origin/feature/ctmp
git log -1 --oneline
git diff --stat 01d948dc 36383502
git diff --shortstat origin/main...HEAD
git diff --find-renames=50% --name-status origin/main...HEAD
```

Review the 136-file checkpoint first. Then use the refreshed three-dot
comparison to cover earlier work and any later fixes. Record the merge
base (`git merge-base origin/main HEAD`) and tip (`git rev-parse HEAD`)
with each review. If either changes, review the intervening diff and
any conflict resolutions before sign-off.

Use the [focused offline commands](shell-planning-and-authorization.md#verification)
after provisioning the pinned dependencies. Inspect tests before running
them. Use temporary stores, anonymous authentication and synthetic data.
Keep the live smoke tests separate. A notebook run can execute real work
even when no chat receives its output.

## Findings to resolve before merge

These are source findings at `36383502`. The proposed checks below still
need to run. No live disclosure or policy change was attempted.

### 1. Can automatic approval count as a human answer?

[ChatReview::issue_permit](../../crates/shell/src/agent_chat/chat_review.rs#L186)
can translate a profile default into a one-use grant. It calls
[record_decision_for_request](../../crates/execution/src/operation_authorization_decision_log.rs#L209),
which supplies `Human` as reviewer. The [confirmation check](../../crates/execution/src/operation_authorization_decision_log.rs#L872)
accepts an attempt grant with one use and a populated reviewer. The log
therefore loses the distinction between automatic admission and a person
answering a prompt. Dispatch reloads rules, so this distinction matters
when a rule changes after planning.

- [ ] Start with an automatic allowance. Require review before dispatch
  of that same attempt. Assert zero invocations until a real answer, one
  invocation after it, and zero after a new denial. Check the audit entry.
- [ ] Give automatic authority and an authenticated review answer distinct
  representations. Only the operation that validates the waiting attempt
  and reviewer should be able to produce the latter. Check older records
  whose origin cannot be established.

### 2. Do row results retain restrictions added inside the child?

[ShellRowExpression::evaluate](../../crates/shell/src/shell_row_expression.rs#L70)
and [ForEachCommand::invoke_row](../../crates/shell/src/for_each_command.rs#L142)
reduce a child output to a Facet value. The [list collector](../../crates/shell/src/shell_row_operation.rs#L235)
projects from the parent input. The child can introduce restrictions
that the parent never had. The single-record path already demonstrates
how [project_facet_output](../../crates/app/src/output/cli_output.rs#L354)
joins both origins.

- [ ] Start with a visible list. Hide a result only inside one child.
  Compare a single record, several rows, a record field, a filtered count
  and `for-each --keep-errors`. Check the returned provenance, saved
  result, diagnostic and actual recipient independently. Repeat with a
  protected reference and with a visible control.
- [ ] Preserve the value and its restrictions through collection, including
  facts learned from excluded rows. Define which operations can release a
  projection before sharing that behavior across collectors.

### 3. Can a profile lose an explicit restriction?

[SkipDefaults](../../crates/shell/src/command_profile_policy.rs#L85)
clears the entire profile rule list for a saved legacy Ask. The built-in
defaults use permit rules, but [CommandProfile](../../crates/shell/src/command_profile.rs#L51)
also accepts restrictive rules. Base catalogue rules are separate.

- [ ] Combine a custom profile denial, a legacy Ask and a matching reusable
  grant. Repeat with explicit review. Both preview and dispatch must retain
  the restriction. Represent fallback permissions separately so disabling
  a default cannot erase a veto.

### 4. Which decisions can a maintainer still duplicate?

- [ ] [PreparedShellCall](../../crates/shell/src/prepared_shell_call.rs#L25)
  owns a command and its review after lowering, but the crate can still
  independently replace [parsed arguments and approval](../../crates/shell/src/shell_pipeline_stage.rs#L8).
  Move construction and validated restoration behind that same boundary.
  Try swapping approvals on two same-shaped parsed commands. The operation
  should be impossible to express or should fail before preparation.
- [ ] [PipelineBehavior](../../crates/shell/src/pipeline_behavior.rs) is
  exhaustive. [Child discovery](../../crates/shell/src/shell_children.rs#L71)
  still defaults to a leaf and [notebook eligibility](../../crates/shell/src/notebook_agent_access.rs#L53)
  classifies deferred commands by name. Add a hypothetical command with
  an executable child. Require an explicit child declaration and derive
  deferred access from it. Test quoted data, aliases and nested switches.
- [ ] [ReviewSubmission](../../crates/shell/src/review_submission.rs#L205)
  publishes policy edits before appending review records. Exercise a
  failure between those writes, retry and reopen. Check the visible policy,
  use count and waiting job against the [recovery contract](authorization-engine-v2-spec.md#4-schema-evolution-and-backward-compatibility).

## Human review of the full branch

The local comparison `ca43c85c...36383502` covered 108 commits and
1,558 changed paths with 50% rename detection. The counts help divide the
work. Refresh them if the base or tip changes. Record reviewer, revisions,
findings and evidence per area. Keep unreviewed paths visible.

| Reviewed | Area, using paths under `crates/` unless stated | Paths | Focus |
| --- | --- | ---: | --- |
| [ ] | `app`, `execution`, `registry`, `registry_execution` | 130 | Authority, cancellation, leases, persistence and schema compatibility |
| [ ] | `shell/src/agent_chat` | 113 | Reviewer identity, resume, disclosure and history |
| [ ] | Remaining `shell` | 372 | Planning, caller scope, rows, streams and policy composition |
| [ ] | `ui_egui` | 190 | Notebook and chat parity, navigation, omnibar and long rule rows |
| [ ] | `entrypoint` | 83 | Direct CLI dispatch, defaults and output |
| [ ] | `azure`, `azure_cli`, `azure_types` | 287 | Service scope, app role changes and response schemas |
| [ ] | `azure_devops`, `azure_devops_cli`, `azure_devops_types` | 194 | Typed requests, filters, scope and effects |
| [ ] | `ctmp`, `ctmp_vox`, `mods` | 45 | Provider identity, wire checks and daemon lifetime |
| [ ] | Remaining crates | 116 | Authentication, service integrations, transport and diagnostics |
| [ ] | Outside `crates/` | 28 | Dependency pins, tooling and documentation |

For an independent review, trace each decision from declaration through
preview, dispatch, retry and release. Give a file, a reachable example,
the expected invariant and a discriminating offline test for each finding.
Separate reproduced failures from risks inferred by inspection. A second
model can help find counterexamples. A human owns the merge decision.

## Evidence and limits

- The checkpoint passed 128 focused tests. The [verification record](shell-planning-and-authorization.md#verification)
  lists three compile errors in `examples/group-management`. Resolve the
  workspace failure and rerun `./check-all.ps1` before merge. Record manual
  GUI observations separately from the headless tests.
- The structured rule index is an offline prototype. Only the opt-in
  [restricted reader](shell-planning-and-authorization.md#step-6b-enforce-release-to-each-recipient)
  implements the subscription proof. A general `where` carries no such
  guarantee. An allowed broad read still needs separate authority.
- The [deferred designs](shell-planning-and-authorization.md#deferred-design-cases)
  remain separate. Avoid expanding the review into new features.
