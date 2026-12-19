# Reviewing feature/ctmp before merge

**Checkpoint on 2026-12-19 (Phase A Stabilization Complete)** · [Shell plan](shell-planning-and-authorization.md) · [Setup and isolated tests](track2-review-and-setup-guide.md#isolated-shell-authorization-checks) · [Design questions](teamystyle-review-proposal.md)

Continue development on `feature/ctmp`. The earlier work-laptop checkpoint was
`363835025b43e5361406c4ceecef67eec8ea4741` (parent `01d948dc`). Phase A
stabilization landed on top of `1ca95d1b` in purpose-separated local commits
(`9ce30fd3`, `2da72bd2`, `9500af1f`, `338256c6`, and the Batch 4 hygiene commit)
resolving all findings below plus the additional P0/P1 items identified in the
independent adversarial audit. Keep the branch under review until a human has
read the changes before merging to `main`.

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

All four findings at `36383502` (plus the independent audit's P0/P1 defects)
have been addressed in Phase A stabilization commits on `feature/ctmp`:

### 1. Can automatic approval count as a human answer? — Resolved (`9ce30fd3`)

[ChatReview::issue_permit](../../crates/shell/src/agent_chat/chat_review.rs)
was removed; `ChatReview::stage_executor` evaluates through
`CommandProfilePolicy::for_agent` against the shared decision log rather than
forging a `Human`-reviewed permit. `CallerPrincipal::NotebookCell { origin: User, .. }`
is no longer conflated with `CallerPrincipal::Human`, `ChatProgress::Review`
carries explicit `reviewer` attribution, supervisor delegation debits parent
budgets atomically on disk, and `CloudTerrastodonExecutor::check_authorization_request`
enforces one strict `Deny > Ask > Permit > Abstain` lattice with identity,
time-window, subspace-drift, and execution-timeout checks.

- [x] Start with an automatic allowance. Require review before dispatch
  of that same attempt. Assert zero invocations until a real answer, one
  invocation after it, and zero after a new denial. Check the audit entry.
- [x] Give automatic authority and an authenticated review answer distinct
  representations. Only the operation that validates the waiting attempt
  and reviewer should be able to produce the latter. Check older records
  whose origin cannot be established.

### 2. Do row results retain restrictions added inside the child? — Resolved (`9500af1f`)

`ShellRowExpression::evaluate`, `ForEachCommand::invoke_row`, row collection,
and `StreamPipeline` now return `(Value, ValueProvenance)` and join child
provenance monotonically. `ForEachCommand` propagates outer provenance into
bound rows and redacts error details under `Hidden`; `LogArgs` refuses `Hidden`
inputs; `chars`/`lines`/`flatten`/`from`/streamed `select` mark `predicate_tainted`
under `Hidden`; `count` checks lineage `predicate_tainted`; `if` propagates
`Hidden + predicate_tainted` control provenance into branches and assignments;
`CliOutput::retain_receipt` preserves `historical_receipt` and `Read` rights;
and `LiveFileHandle::access` requires an executor-admitted stage token.

- [x] Start with a visible list. Hide a result only inside one child.
  Compare a single record, several rows, a record field, a filtered count
  and `for-each --keep-errors`. Check the returned provenance, saved
  result, diagnostic and actual recipient independently. Repeat with a
  protected reference and with a visible control.
- [x] Preserve the value and its restrictions through collection, including
  facts learned from excluded rows. Define which operations can release a
  projection before sharing that behavior across collectors.

### 3. Can a profile lose an explicit restriction? — Resolved (`9ce30fd3`)

`CommandProfilePolicy` now narrows only fallback default allows via
`ShellRuleEngine::restrict_defaults` instead of clearing `profile.rules`,
preserving explicit profile `Deny` and `RequireReview` rules, and
`AgentApprovalPolicy` enforces `read_only` `Deny` without dropping it.

- [x] Combine a custom profile denial, a legacy Ask and a matching reusable
  grant. Repeat with explicit review. Both preview and dispatch must retain
  the restriction. Represent fallback permissions separately so disabling
  a default cannot erase a veto.

### 4. Which decisions can a maintainer still duplicate? — Resolved (`9ce30fd3`, `9500af1f`, `338256c6`)

- [x] [PreparedShellCall](../../crates/shell/src/prepared_shell_call.rs)
  now owns lowering, recursive child plans (`IfCommand` and lexically scoped
  `run-as agent { ... }` blocks via `RunAsCommand`), and `attempt_id`-checked
  resume. Detached `CloudTerrastodonPreparedShellExpression.stages` and
  `invoke_nested` were removed, and `ShellPipelineStage` fields were sealed.
- [x] [ShellChildren](../../crates/shell/src/shell_children.rs) matches every
  `ShellCommand` exhaustively (no wildcard `_ => Self::Leaf`), and
  [NotebookAgentAccess](../../crates/shell/src/notebook_agent_access.rs)
  classifies deferred commands by registered shape rather than name.
- [x] [ReviewSubmission](../../crates/shell/src/review_submission.rs)
  publishes review rules atomically with the log batch, and
  `NotebookCellApproval` `"Also grant these permissions to agents"` no longer
  fails with duplicate stage answers.
- [x] Daily-driver GUI stability (`338256c6`): `LoadState` stale-while-revalidate
  removed implicit spinners and `invalidate_chat` full-pane blanking; live chat
  tips skip O(N²) `rich_revisions` replays; rules/permissions tables use
  resizable Action columns, vertical column stacking, principal-specific profile
  dropdowns, and persisted `Delete` for disabled legacy/user rules; `OperationPage`
  checks foreign providers across all stages without leaking Agent Chat disclosure
  controls; `agent_chat` saves trigger one reload; Omnibar Studio renders below
  the toolbar with `Ctrl+Enter` and focus-safe shortcuts; and
  `ReviewResponseDraftEditor` validates cleanly on frame 0.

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

- **Phase A Verification (2026-12-19, offline `--locked`):**
  - Direct Serde dependency check across all 52 workspace packages: **0 direct Serde dependencies**.
  - `cargo check --offline --locked --workspace --tests --examples`: **passed across all 52 crates** (including `examples/group-management`, whose 3 compile errors are fixed).
  - `cargo clippy --offline --locked --workspace --all-targets --all-features -- -D warnings`: **passed with 0 Clippy warnings across all 52 crates** (only the 6 pre-existing Cargo manifest unused-dependency warnings remain in `azure_types`, `hcl_types`, `ui_egui`, and `zombies`).
  - `cargo test --offline --locked -p cloud_terrastodon_execution -p cloud_terrastodon_app -p cloud_terrastodon_shell -p cloud_terrastodon_ui_egui -- --test-threads=6`: **744 passed, 0 failed** (`app` 61, `execution` 82 + 2 doctests, `shell` 261, `ui_egui` 338).
  - `cargo test --offline --locked -p cloud-terrastodon-group-management -- --test-threads=6`: **36 passed, 0 failed** (33 unit + 3 CLI integration).
  - `cargo test --offline --locked -p cloud_terrastodon_azure_types -p cloud_terrastodon_azure --lib -- assignment --test-threads=6`: **19 passed, 0 failed** (including `EntraAppRoleAssignmentId` delimiter/whitespace validation and Windows case-disambiguated remove `CacheKey`).
  - `teamy-docs`: added **Questions for a design review** to `src/teamystyle.md`; `scripts/build.ps1` and `scripts/check-links.ps1` passed (4,740 local references across 93 HTML documents).
- **Removed unwired prototypes (`2da72bd2`):** The unwired `StructuredRuleIndex` and `SubscriptionQuery` prototype files were deleted from `feature/ctmp` (recoverable from Git history) so Monday human review covers live production paths only.
- **Temporary git pins & Makepad Relax:** Root `Cargo.toml` retains temporary git-rev `[patch.crates-io]` and `[patch."<git-url>"]` entries while testing `teamy-figue` provenance; restore published crates.io pins before release per [UPDATING_FACET.md](../UPDATING_FACET.md). Upstream Makepad PR #1623 (`e613a9e6a`) now supports `[patch."<git-url>"]` overrides on git-source sibling path dependencies (`relax check cloud_terrastodon_shell`: 32 crates, 119,607 body owners, 0 errors; see [makepad-relax-compatibility.md](../makepad-relax-compatibility.md)).
- **Deferred Phase C designs:** Active Shell Kernels + `Shells` view, 1-to-1 Personas ↔ System Prompts, live Four-Sided Coin cutover, generalized `ScopeBound<K>`, and statically knowable `exec` remain held for a fresh post-merge branch.
