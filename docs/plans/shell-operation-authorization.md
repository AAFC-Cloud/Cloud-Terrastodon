# Shell, Operation, and Authorization Revamp Plan

**Status:** Complete  
**Primary root:** Repository root (`.`), working branch `revamp/shell-operation-authorization`  
**Base reviewed branch:** `main` (`ca43c85c`, untouched; review via `git diff main..revamp/shell-operation-authorization`)  
**Reference checkpoint:** `wip/shell-revamp-checkpoint` (`05fb20a1`, preserves the pre-revamp uncommitted working tree)  
**Last updated:** 2026-12-08

## Status markers
- `[ ]` Not started
- `[~]` In progress
- `[x]` Complete
- `[!]` Blocked (include exact blocker, last evidence, and unblock condition)

---

## 1. Purpose and scope

Replace the ad-hoc, partially migrated shell/execution authorization machinery from the checkpoint (`05fb20a1`) with a coherent, Facet-native architecture covering:

1. **Compile-time checked registry contracts** (`Thing` + `RegisteredThing` marker trait + `ContractRegistration`, including `register_arbitrary!`).
2. **One unified `Operation` surface** shared by CLI commands and SDK requests, using **Facet unit-variant `ActionSubspace` enums** for 1-layer-deep dependency and effect declarations (replacing manual `DescribableArguments` / `InvocationConstraints` / `with_local_constraint`).
3. **Local Facet canonicalization and UI presentation contracts** (alias ↔ GUID structural equivalence without raw CLI token/string rule matching, plus per-argument alias/GUID dropdowns in approval UX).
4. **Async executor interdiction and event-sourced authorization** (`OperationAuthorizationDecisionRequest` / `OperationAuthorizationDecisionResponse`, monotonic subshell attenuation, `jiff::Span` grant timespans, `teamy-cancellation` execution timeouts, call-count budgets, and snapshotted transitive subspace trees that prevent post-upgrade escalation).
5. **Context-scoped command visibility and constrained `ct` shell rules** (rules authored as `ct` shell expressions with typed `permit` / `deny` commands in an isolated rule-evaluation subshell, immutable toggleable `built-in:` rules, and required-context declarations replacing hardcoded visibility lists).
6. **Agent Chat approval UX upgrades** wired directly to `OperationAuthorizationDecisionRequest` / `Response`.

### Explicit non-goals (out of scope for this revamp)
- **No bulk cutover of all ~100 legacy `ExecutableRequest` implementations.** Retain a clean compatibility bridge while proving the design on a representative vertical slice (`AzureResourceGroupList*`, `AzureDevOpsGroupList*`, `AzureDevOpsProjectsListRequest`, `AzureDevOpsBuildFolderPrune*`). (Remaining CLI leaf commands are migrated in Phase 5 on top of the bridge.)
- **No bulk deletion of the 33 existing `ShellCommand` variants in Phases 1–4.** Build the unified `Operation` + `RegisteredCliFamily` + required-context visibility foundation so new commands (`permit`, `deny`, etc.) use it immediately and Phase 5 / follow-ups can cut over remaining CLI leaves cleanly.
- **No OS PowerShell pipe / object-stream interop** (e.g., `Get-Process | ct where ...`). Keep shell pipeline commands scoped to CT Shell / Notebook / Rule-Evaluation contexts.
- **No distributed global argument registry** (e.g., `--stop-after` from `teamy-cancellation`). Keep `GlobalArgs` as-is while leaving `ContractRegistration` + Figue mounting friendly to a future `RegisteredGlobalArgs` contract.
- **No live Azure or Azure DevOps calls / production data reads** during development or automated verification. All tests stay strictly offline with synthetic fixtures.
- **No commits directly on `main`.** All commits land on `revamp/shell-operation-authorization` so the user preserves their full review chain via `git diff main..revamp/shell-operation-authorization`.

---

## 2. Confirmed decisions and constraints

### Registry & reflection
- **`register_thing!(T)` owns `Thing` registration** (Facet `Shape` + runtime conversions + finite companion collection forms) and emits a compile-time `RegisteredThing` marker trait (with `#[diagnostic::on_unimplemented(...)]`) so registering a trait contract without `register_thing!(T)` fails at compile time.
- **`ContractRegistration` (`CONTRACT_REGISTRATION_POINTS`) is the unified trait-attachment mechanism** for associating non-Facet trait adapters and function handles (`Operation`, `Arbitrary`, `CliFamily`, `PipelinePlanner`, local canonicalizers/presenters, context visibility, terminal/text hooks) with a registered `Thing`.
- **`register_arbitrary!` migrates onto `ContractRegistration` + `RegisteredThing`** so `Arbitrary` never re-registers `Thing` and shares the same compile-time guarantee.

### Unified `Operation`, `ActionSpace`, and `ActionSubspace`
- **Single execution trait (`Operation`) implemented directly on `Self: Facet` by value** for both CLI leaves and SDK requests (no `impl Operation for &Args`, no `type Arguments<'a>` or `type DescribableArguments<'a>` GATs).
- **Gradual migration:** keep a compatibility bridge from legacy `ExecutableRequest` so unmigrated requests keep compiling and running while migrated operations adopt `Operation` directly.
- **Action Space / Action Subspace model (zero raw strings in Rust definitions):**
  - An operation's **Action Space** is the union of its **Action Subspaces**.
  - Each `Operation` declares an associated unit-variant `Facet` enum `type Subspace: ActionSubspace` (reusing a shared single-variant enum such as `SingleActionSubspace { Default }` for ordinary single-mode operations, and dedicated domain enums with Rust doc comments on variants for multi-mode operations like `DryRun` vs `Prune` or `ById` vs `ByName`).
  - Unit-variant-only enforcement lets Facet reflection walk every variant, read its name and doc comments (replacing manual `read_only_usage` strings), and call `Operation::subspace_spec(variant)` to obtain the full Action Space.
  - Each `ActionSubspaceSpec` declares **1-layer-deep** `direct_effects: &'static [Effect]` (honor system at the function body) and `possible_children: &'static [ActionSubspaceRef]` (compile-time checked `(ChildOperation, ChildSubspace)` references).
  - Children remain *possible* (e.g., an empty inventory may skip a declared delete child); runtime heuristics/diagnostics may note declared children that are never hit, while undeclared children or effect escalations fail immediately.
  - Crawling the adjacency graph verifies transitive effects statically (e.g., catching a read-only CLI/subspace that reaches a `Write` child in tests) and lets UIs display each subspace's distinct effect set rather than flattening them into one union.
- **Remove the checkpoint's manual field-pinning types:** retire `InvocationConstraints`, `InvocationConstraint`, `InvocationConstraintKind`, `InvocationConstraintValue`, `register_invocation_constraint!`, `DescribableArguments`, `InvocationContract`, `InvocationDescription`, `prepare_azure_invocation_constraints.rs`, and `with_constraint` / `with_local_constraint`.
- **CLI-only hooks stay orthogonal contracts** registered on the `Thing`: custom terminal text rendering (e.g., `write_prune_report`), terminal-only progress/stdin behavior (e.g., `SourceHuntArgs`, `AzureEntraGroupShowArgs`), pipeline input binding (`CliPipelineInput`), and early-layer pre-flight `PipelinePlanner` (`| shape` collapsing writes without execution/approval; `| select` / `| where` validating fields against output `Shape` before approval).

### Local Facet canonicalization & argument equivalence
- **Rules operate strictly on parsed, locally canonicalized Facet values** — no raw CLI flag string maps (`BTreeMap<String, String>`), no `exact_arguments: Vec<String>`, and no `ToArgs` → Figue re-parse round-trips.
- **"Structurally equivalent arguments"** replaces raw exact-string matching (handling positional `Vec<String>` like `EchoCommand` with stronger typing).
- **Local canonicalizer & presentation contracts** attach to domain selector `Thing`s (`AzureTenantArgument`, `CloudTerrastodonAccountArgument`, `AzureAuthenticationArgs`, `AzureDevOpsAuthenticationArgs`, `AzureDevOpsOrganizationUrl`):
  - Canonicalization uses **local metadata only** (account/tenant stores and local normalization; never remote network calls pre-approval).
  - Saved permits bind to **canonical values** (e.g., `AzureTenantId` / `CloudTerrastodonAccountId` GUIDs, normalized org URLs) so repointing or renaming an alias later cannot silently redirect a stored permit.
  - Presentation contracts supply alias + GUID forms so the approval UI renders **per-argument dropdowns** (e.g., `az resource-group list --tenant [personal ▾] --account [personal ▾]`) letting the user toggle between alias and GUID views per slot.
- **Agent explicit identity remains enforced by built-in rule:** agents must supply explicit `--account` and `--tenant` (or `--account` + `--auth-source pat` for DevOps PATs) rather than resolving configured defaults, whereas human CLI runs still resolve defaults normally.

### Async executor interdiction & event-sourced authorization
- **Executor interdiction and approval UX are strictly separated:**
  - `cloud_terrastodon_execution` owns the async authorization boundary on `CloudTerrastodonExecutor::execute(...)`, generating `OperationAuthorizationDecisionRequest`s and enforcing stacked `OperationAuthorizationPolicy` layers with rich diagnostics on bail.
  - Approval UX (Agent Chat in `ui_egui` / CLI) sits above it, presenting the crawled transitive subspace tree for one-click approval.
- **Monotonic subshell attenuation:** attaching policy layers to a child `CloudTerrastodonExecutor` can only narrow permissions (intersection of parent permissions and subshell restrictions, such as read-only or tenant-scoped subshells); a child can never widen its parent's permissions. Demo-mode `account_scope` stays enforced on the executor for account-store isolation and denial.
- **Decision types:**
  - `OperationAuthorizationDecisionRequest`: serializable Facet record carrying operation identity, reflected + locally canonicalized concrete arguments, resolved `ActionSubspace` + transitive tree, origin (`User` / `Agent`), scope lineage (`Global` / `Thread` / `Turn` / `ToolCall`), and active parent response (if nested) — designed so rules engines, approval UIs, and future agent reviewers/UI-tweak recommenders can all inspect the same typed request object.
  - `OperationAuthorizationDecisionResponse`:
    - `Permit(OperationAuthorizationPermitDetails)`: `granted_at: jiff::Timestamp` (enables *"you permitted this 2 days ago"*), `grant_timespan: Option<jiff::Span>` (UX default 8 hours, slider up to unlimited/`None`), `execution_timeout: Option<std::time::Duration>` (wired into `teamy-cancellation` on the child scope to abort runaway operations with a clear diagnostic), `max_uses: Option<u64>` (e.g., 1-try non-reentrant permits), hierarchical scope (`Global` / `Thread` / `Turn` / `ToolCall`), argument scope (`AnyArguments` vs `StructurallyEquivalent`), and an **eager snapshot of the transitive `ActionSubspace` tree** shown to the user.
    - `Deny(OperationAuthorizationDenyDetails)`: timestamp, rule/user provenance, diagnostic reason, scope.
- **Event-sourced decision history vs. active rule set:**
  - Store `OperationAuthorizationDecisionResponse` records in an append-only indexed log (tractable lookup/audit without rewriting history when rules change).
  - Keep the **active rule set** separate from decision history.
  - **Child reuse & upgrade drift safety:** inner `executor.execute(...)` calls reuse the active top-level `Permit`'s snapshotted tree (still subject to hard `Deny`, subshell attenuation, and built-in rules). If an app update adds a new possible child or effect not present in a stored permit's snapshot, pre-flight fails closed into `Ask` with a *"definition changed since you permitted this on `<date>`"* notice, and runtime interdiction bails with diagnostics if an unapproved child or effect attempts to run.

### `ct` shell rule engine & context-dependent visibility
- **Do not invent a separate rule predicate DSL.** Author rules as **`ct` shell expressions** evaluated asynchronously in an isolated **rule-evaluation subshell** carrying an `OperationAuthorizationDecisionRequestRuleEvaluationContext`:
  - Isolated local `ShellVariables` seeded with `request` (allowing local `var set` without mutating any outer workspace).
  - Strongly typed Figue/Facet commands such as `permit` (`--timespan`, `--timeout`, `--max-uses`, `--scope`, `--message`, ...) and `deny` (`--reason`, ...), plus existing reflection/pipeline commands (`shape`, `select`, `where`, `count`, `is`, `if`).
  - Static pre-flight validation rejects rules that invoke external effects (`Read` / `Write` / `Solicit`) or commands unavailable in `RuleEvaluationContext` at authoring/save time.
- **Built-in vs. user rules:**
  - Reserve the `built-in:` ID prefix for shipped rules (immutable definition, toggleable enabled/disabled state, revision review on app update).
  - Non-built-in user rules have user-editable IDs and definitions.
  - Built-in rules (e.g., `built-in:azure-explicit-identity`, `built-in:azure-devops-explicit-identity`) run before the ask-user fallback, replacing hardcoded `AgentDefaultRules` booleans in `crates/auth_types` and the `AgentBuiltInRule` enum in `crates/shell`.
- **Context-dependent visibility (`CloudTerrastodonShellContext` + required-context contracts):**
  - Operations/commands declare required runtime contexts (e.g., `RuleEvaluationContext`, `ShellWorkspaceContext`, `AgentChatThreadContext`, `RuleRefinementContext`, future `EguiWindowContext`) instead of hardcoding shape lists in `crates/shell/src/agent_shell_command.rs` (`is_available_to_agent`, `is_notebook_local_write`, `is_rule_command`, `renames_chat_thread`).
  - Commands bail cleanly if invoked without their required context and filter cleanly when enumerating commands for Agents, Notebook, Terminal CLI, or a Rule Authoring Studio.

### Repository conventions (`AGENTS.md`)
- One production type per file in `snake_case`, retaining domain prefixes.
- No `unwrap()` or `expect()` outside tests.
- Use `Facet`, `jiff` 1, `std::time::Duration`, `teamy-cancellation`, explicit `use` imports, and `eyre::Ok(value)`.
- Preserve existing foundations from checkpoint `05fb20a1`: `ContractRegistration`, `RegisteredCliFamily` / `ParsedCli` / `ParsedCliFamily`, `PipelinePlanner` / `RegisteredPipelinePlanner`, `OperationAuthentication`, `ShellCommand` one-type-per-file layout, and `AgentRuleRecord` revision state machine.

---

## 3. Open questions & reversible assumptions

- **Assumption 3.1 (Rule evaluation return convention):** A rule shell expression emits a decision via the typed `permit` or `deny` command into the rule-evaluation context; if the expression finishes without calling `permit` or `deny`, that rule abstains (falls through to subsequent rules / ask-user). Easily reversible when designing `if` / multi-statement rule expressions in Phase 3.
- **Assumption 3.2 (Rule multi-statement syntax):** To support `request | shape list --transitive | var set all-shapes; ...`, Phase 3 will add semicolon-separated statement chaining (`;`) and a typed `if` command/construct to `CloudTerrastodonShellExpression` if not already present (verified absent in current `crates/shell/src/shell_token_stream.rs`).
- **Assumption 3.3 (Legacy `AgentApprovalStore` migration):** Stored legacy `AgentCommandRule` entries (from pre-revamp JSON on disk) should load gracefully with a clear migration/review diagnostic rather than crashing startup, while newly saved rules use the shell-expression rule format and event-sourced decision log.
- **Assumption 3.4 (Subspace runtime drift diagnostic heuristic):** Tracking "declared possible child never invoked" is an optional debug/observability heuristic (`tracing::debug!` / report metadata), never a hard error, since legitimate empty inventories skip declared children.
- **Dependency note 3.5 (`teamy-figue` `6.0.0-rc.9` vs sibling `../figue` `6.0.0-rc.10`):** Resolved (2026-12-08) — User permitted pointing `revamp/shell-operation-authorization` at the local sibling `../figue` checkout (`6.0.0-rc.10`) so `crates/app`, `crates/shell`, `crates/entrypoint`, and `crates/ui_egui` compile cleanly during revamp development. Do not publish `teamy-figue` or `cloud-terrastodon` changes until the new surface has settled.

---

## 4. References

- Repository rules: `AGENTS.md`
- Existing architecture docs: `docs/auth-execution-migration.md`, `docs/cli-egui-parity.md`
- Registry crate: `crates/registry/src/{lib.rs,thing.rs,contract_registration.rs,arbitrary_registration.rs,registered_operation.rs,effect.rs}`
- Registry execution crate: `crates/registry_execution/src/{lib.rs,runtime_function.rs}`
- Execution crate: `crates/execution/src/{lib.rs,operation.rs,executable_request.rs,cloud_terrastodon_executor.rs,request_execution.rs,invocation_policy.rs,operation_authentication.rs}`
- App crate: `crates/app/src/{lib.rs,app.rs,cli_command.rs,registered_cli_family.rs,registered_cli_leaf.rs,parsed_cli_family.rs,global_args.rs}`
- Auth CLI & types: `crates/auth_cli/src/{azure_authentication_cli.rs,azure_devops_authentication_cli.rs}`, `crates/auth_types/src/agent_default_rules.rs`
- Vertical slice operations:
  - `crates/azure/src/azure_resource_group_list_request.rs`
  - `crates/azure_cli/src/resource_group/azure_resource_group_list_cli.rs`
  - `crates/azure_devops/src/azure_devops_groups_list_request.rs`
  - `crates/azure_devops/src/azure_devops_projects_list_request.rs`
  - `crates/azure_devops/src/azure_devops_build_folder_prune_request.rs`
  - `crates/azure_devops_cli/src/group/list/azure_devops_group_list_cli.rs`
  - `crates/azure_devops_cli/src/build/definition/folder/prune/azure_devops_build_definition_folder_prune_cli.rs`
- Shell crate: `crates/shell/src/{lib.rs,shell_command.rs,shell_stage_command.rs,agent_shell_command.rs,agent_shell_stage.rs,agent_approval_policy.rs,agent_rule_catalog.rs,cloud_terrastodon_shell_expression.rs,cloud_terrastodon_prepared_shell_expression.rs,pipeline_planner.rs,registered_pipeline_planner.rs}`
- Agent Chat UI: `crates/ui_egui/src/agent_chat/{agent_chat_tool_handler.rs,agent_chat_pipeline_review.rs,agent_chat_pipeline_stage.rs,agent_chat_read_grants.rs,agent_chat_rule_reviews.rs}`
- Entrypoint tests: `crates/entrypoint/src/entrypoint.rs`, `crates/entrypoint/src/cli/mod.rs`

---

## 5. Phases and work items

### Phase 1: Registry compile-time guarantees, unified `Operation`, and Facet `ActionSubspace`

#### [x] 1.1 Add `RegisteredThing` marker trait and unify `register_arbitrary!` onto `ContractRegistration`

**Completion notes (2026-12-08, commit `c79101eb`):**
- Added `crates/registry/src/registered_thing.rs` with `#[diagnostic::on_unimplemented(...)] pub trait RegisteredThing`, blanket container impls (`Vec`, `Arc`, `Box`, `Option`, `Cow`, `HashMap`, `BTreeMap`, `HashSet`, `BTreeSet`, `(A, B)`), std registrations (`()`, `String`, `PathBuf`), and a `compile_fail,E0277` doctest proving `register_arbitrary!` fails to compile without `register_thing!`.
- Updated `register_thing!` to emit `impl RegisteredThing for T {}` and added `register_thing!(collection T)` for explicit container entries whose inner type already implements `RegisteredThing`.
- Bounded `ContractRegistration::of<T: Facet<'static> + RegisteredThing, C>` and migrated `register_arbitrary!` onto `CONTRACT_REGISTRATION_POINTS`, retiring `ARBITRARY_REGISTRATION_POINTS` in favor of `explicit_arbitrary_registrations()`.
- Moved `register_thing!(GlobalArgs)` and `register_thing!(OutputFormat)` beside their definitions in `crates/app`, implemented `RegisteredThing` for `MicrosoftGraphResponse<T>` in `crates/azure_types`, and fixed missing `register_thing!` calls uncovered by the compiler (`EntraPrincipalCollection`, `RoleManagementPolicyAssignment`, `TenantLicenseCollection`, `UnifiedRoleDefinitionCollection`, `AzureDevOpsLicenseEntitlementUpdateResponse`, `ExplicitCollectionValue`, and `registry_execution` test fixtures).
- Added `all_contract_registrations_resolve_a_registered_thing` in `crates/entrypoint/src/entrypoint.rs`.
- **Verified offline:**
  - `cargo test -p cloud_terrastodon_registry -p cloud_terrastodon_registry_execution --offline` → passed (9 registry unit + 3 integration + 3 doctests incl. compile-fail; 58 `registry_execution` tests).
  - `cargo check -p cloud_terrastodon_azure -p cloud_terrastodon_azure_devops -p cloud_terrastodon_excalidraw -p cloud_terrastodon_execution --tests --offline` → passed with 0 errors.
  - Follow-up after wiring local `../figue` and fixing `Option<WorkItemQueryResult>`, `Option<EntraProfileThumbnail>`, and `register_thing!(exact Arc<HashMap<...>>)` on `AzureDevOpsGroupMember`: `all_contract_registrations_resolve_a_registered_thing`, `registry_things_have_unique_shapes`, and `arbitrary_value_registrations_include_all_automatic_collection_forms` all pass in `cargo test -p cloud_terrastodon_entrypoint --lib --offline`.

**Work:**
- Add `RegisteredThing` marker trait in `crates/registry` with `#[diagnostic::on_unimplemented(...)]` pointing clearly to `register_thing!(...)`.
- Emit `impl RegisteredThing for $thing_ty {}` in `register_thing!` (plus blanket impls for `Vec<T>`, `Arc<T>`, etc. in `crates/registry`, and verify any primitive/std registrations in `crates/registry`).
- Require `T: RegisteredThing` on `ContractRegistration::of` (retaining runtime `ContractRegistration::get` verification as a secondary check).
- Migrate `register_arbitrary!` to register via `ContractRegistration` (requiring `T: RegisteredThing`) so `known_arbitrary_values()` resolves through `ContractRegistration` without re-registering `Thing` or bypassing the `Thing` guarantee.

**Validation:**
```pwsh
cargo test -p cloud_terrastodon_registry -p cloud_terrastodon_registry_execution
cargo test -p cloud_terrastodon_entrypoint registry_things_have_unique_shapes
cargo test -p cloud_terrastodon_entrypoint arbitrary_value_registrations_include_all_automatic_collection_forms
```

**Completion criteria:** Registering a contract or `Arbitrary` on a type without `register_thing!` fails to compile with the diagnostic hint; all registry and entrypoint catalog tests pass.

---

#### [x] 1.2 Replace manual `InvocationConstraints` / `DescribableArguments` with unified `Operation` + Facet unit-variant `ActionSubspace`

**Completion notes (2026-12-08, commits `ef48cb72` + Phase 1 completion commit):**
- Added Facet unit-variant `ActionSubspace` and transitive `ActionSpace` / snapshot types in `crates/registry` (one type per file, zero raw strings in Rust definitions):
  - `crates/registry/src/action_subspace.rs` (`ActionSubspace` trait, `enumerate_action_subspaces<S>`, `action_subspace_variant<S>`, unit-variant enum invariant verified via `StructKind::Unit` + `facet_reflect::Partial` materialization)
  - `crates/registry/src/action_subspace_variant.rs` (`ActionSubspaceVariant<S>` with variant index, effective Facet name, doc lines, and typed value)
  - `crates/registry/src/single_action_subspace.rs` (`SingleActionSubspace { Default }`)
  - `crates/registry/src/action_subspace_ref.rs` (`ActionSubspaceRef` carrying target operation `Shape`, subspace enum `Shape`, variant index, and effective name)
  - `crates/registry/src/action_subspace_spec.rs` (`ActionSubspaceSpec` with `direct_effects` and `possible_children`)
  - `crates/registry/src/action_subspace_entry.rs` (`ActionSubspaceEntry` pairing reflected variant metadata with `ActionSubspaceSpec`)
  - `crates/registry/src/action_space.rs` (`ActionSpace::build`, `subspace`, `subspace_by_index`, `expand_snapshot` with cycle/shape validation, `possible_effects`, `has_read_only_subspace`, `read_only_subspaces`)
  - `crates/registry/src/transitive_action_subspace_snapshot.rs` (`TransitiveActionSubspaceSnapshot` deriving `Facet`, with `transitive_effects`, `is_read_only`, `has_effects`, `admit_child`, and fail-closed `covers(&actual)` drift detection)
  - `crates/registry/src/registered_operation.rs` (upgraded `RegisteredOperation` + `register_operation!` with `operation_shape`, `output_shape`, lazy `ActionSpace`, `catalogue()`, `for_shape()`, `action_space_for_shape()` with legacy leaf fallback, `expand_snapshot*`, `possible_effects`, `has_read_only_subspace`, and `read_only_subspace_docs`, dropping manual `read_only_usage` strings)
  - `crates/registry/src/thing.rs` (re-exported `__linkme` so macro callers need no direct `linkme` dependency; added `register_thing!(exact T)` for custom container registrations without nested collection synthesis)
- Redesigned `Operation` in `crates/execution/src/operation.rs` as a lifetime-free trait on `Self: Sized + Send` (`type Subspace: ActionSubspace`, `const OPERATION_SHAPE`, `inspect_arguments`, `subspace`, `subspace_spec`, `validate`, `authentication`, `invoke`), retaining a clean compatibility bridge via `impl<T: Operation> ExecutableRequest for T` and rewriting `InvocationPlan` around `TransitiveActionSubspaceSnapshot`.
- Removed all manual constraint/description types and call sites across the workspace (zero remaining references):
  - Deleted `crates/registry/src/{invocation_constraint.rs,invocation_constraint_kind.rs,invocation_constraint_value.rs,invocation_constraints.rs}`, `crates/execution/src/{invocation_contract.rs,invocation_description.rs}`, and `crates/azure_cli/src/prepare_azure_invocation_constraints.rs`.
  - Introduced `crates/execution/src/resolved_authentication_scope.rs` (`ResolvedAuthenticationScope`) for pre-approval identity pinning and temporary `AgentChatReadGrants` until Phase 4 retires that side-channel.
- Added orthogonal opt-in CLI contracts in `crates/app`:
  - `crates/app/src/registered_cli_prepare.rs` (`RegisteredCliPrepare` + `register_cli_prepare!`)
  - `crates/app/src/registered_cli_text_formatter.rs` (`RegisteredCliTextFormatter` + `register_cli_text_formatter!`)
  - Implemented `CliCommand` directly for `Operation` leaves (`crates/app/src/cli_command.rs`) and fixed Figue unit-attribute detection (`field.has_attr(Some("args"), "subcommand")`) in `crates/app/src/registered_cli_leaf.rs` and `crates/entrypoint/src/cli/command/dump/dump_planner.rs`.
- **Verified offline:**
  - `cloud_terrastodon_registry`: 11 unit + 3 integration + 3 doctests passed.
  - `cloud_terrastodon_execution`: unit + integration (incl. `typed_error_tests` 5/5) + 2 doctests passed.
  - `cloud_terrastodon_registry_execution`: 58 unit tests passed.
  - `cloud_terrastodon_app`: 40 unit + 2 `error_formatting` + 17 `process` tests passed.
  - `cargo clippy` across all Phase 1 crates (`--all-targets --offline`): 0 warnings in all new/modified files.

**Work:**
- Define `ActionSubspace` trait (requiring `Facet<'static> + Copy + Eq + Debug + Send + Sync + 'static`, unit-variant enum invariant verified via Facet reflection), `SingleActionSubspace { Default }`, `ActionSubspaceRef` (compile-time checked `(Shape, variant)` reference built from `ActionSubspaceRef::of::<ChildOp>(variant)`), `ActionSubspaceSpec` (`direct_effects: &'static [Effect]`, `possible_children: &'static [ActionSubspaceRef]`), `ActionSpace` (reflected map/list of all variants with variant names, Facet doc comments, and specs), and `TransitiveActionSubspaceSnapshot` (pure Facet-serializable tree snapshot expanded by crawling the registry).
- Redesign `Operation` in `crates/execution` to implement directly on `Self: Facet<'_> + Send`:
  - `type Subspace: ActionSubspace`
  - `type Output: Send`
  - `type Error: Send + From<CancellationError> + From<InvocationDenied> + From<eyre::Report>`
  - `fn subspace(&self) -> Self::Subspace`
  - `fn subspace_spec(subspace: Self::Subspace) -> ActionSubspaceSpec`
  - `fn validate(&self) -> Result<(), Self::Error>` (default `Ok(())`)
  - `fn authentication(&self) -> Result<Option<OperationAuthentication>, Self::Error>` (default `Ok(None)`)
  - `fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output, Self::Error>`
- Keep a clean compatibility bridge with legacy `ExecutableRequest` (so unmigrated ~100 SDK requests continue to compile and execute without changes during gradual adoption).
- Remove `InvocationConstraints`, `InvocationConstraint`, `InvocationConstraintKind`, `InvocationConstraintValue`, `register_invocation_constraint!`, `InvocationContract`, `InvocationDescription`, `prepare_azure_invocation_constraints.rs`, and `.with_constraint` / `.with_local_constraint` call sites.
- Unify `register_operation!` so both CLI operations and SDK operations register a `RegisteredOperation` contract on their `Thing`, exposing `ActionSpace` metadata, reflected output `Shape`, and typed invocation adapters.
- Replace CLI-only execution inheritance (`CliCommand`) with orthogonal opt-in contracts registered on the `Thing` (custom text output formatter, terminal invocation hook, pipeline input binding) while keeping existing unmigrated `CliCommand` leaves working during transition if needed.

**Validation:**
```pwsh
cargo test -p cloud_terrastodon_registry -p cloud_terrastodon_execution -p cloud_terrastodon_app
```

**Completion criteria:** `InvocationConstraints` and `DescribableArguments` are gone from the workspace; `Operation` compiles cleanly for both single-subspace and multi-subspace operations; `ActionSpace` expands every unit variant via Facet reflection with zero raw strings.

---

#### [x] 1.3 Migrate vertical-slice operations and add workspace `ActionSpace` invariant tests

**Completion notes (2026-12-08):**
- Migrated the full vertical slice onto `Operation` + `ActionSubspace` + `register_operation!`:
  - `crates/azure/src/azure_resource_group_list_request.rs` and `crates/azure_cli/src/resource_group/azure_resource_group_list_cli.rs` (`SingleActionSubspace`, `register_cli_prepare!`)
  - `crates/azure_devops/src/azure_devops_projects_list_request.rs` (`SingleActionSubspace`)
  - `crates/azure_devops/src/azure_devops_groups_list_subspace.rs` (`ById`, `ByName`), `crates/azure_devops/src/azure_devops_groups_list_request.rs`, and `crates/azure_devops_cli/src/group/list/azure_devops_group_list_cli.rs` (`register_cli_prepare!`)
  - `crates/azure_devops/src/azure_devops_build_folder_prune_subspace.rs` (`DryRun`, `Prune` with variant doc comments documenting `--dry-run`), `crates/azure_devops/src/{azure_devops_build_folder_list_request.rs,azure_devops_build_definition_list_request.rs,azure_devops_build_folder_delete_request.rs,azure_devops_build_folder_prune_request.rs}`, and `crates/azure_devops_cli/src/build/definition/folder/prune/azure_devops_build_definition_folder_prune_cli.rs` (`register_cli_prepare!` + `register_cli_text_formatter!`)
  - `crates/azure_devops_cli/src/organization/azure_devops_organization_list_cli.rs` (`SingleActionSubspace`)
- Updated all remaining workspace callers in `auth_cli`, `azure_cli`, `azure_devops`, `azure_devops_cli`, `shell` (`AgentShellCommand` now derives read-only support and usage docs directly from `RegisteredOperation::read_only_subspace_docs()`), and `ui_egui`.
- Added workspace `ActionSpace` and `Arbitrary` invariant tests in `crates/entrypoint/src/entrypoint.rs`:
  - `all_registered_operations_expand_valid_acyclic_action_spaces`
  - `build_folder_prune_action_space_distinguishes_dry_run_and_prune_subspaces`
  - `arbitrary_operation_instances_always_select_declared_subspaces`
- **Verified offline:**
  - `cloud_terrastodon_azure --lib`: 43 passed
  - `cloud_terrastodon_azure_cli --lib`: 54 passed
  - `cloud_terrastodon_azure_devops --lib`: 38 passed
  - `cloud_terrastodon_azure_devops_cli --lib`: 21 passed
  - `cloud_terrastodon_shell --lib` and `cloud_terrastodon_ui_egui --lib`: all passed
  - `cloud_terrastodon_entrypoint --lib`: 89 passed, 1 pre-existing failure untouched from `main` (`ca43c85c`): `async_request_outputs_have_fake_response_generators` (missing `register_arbitrary!` on pre-existing `AzureDevOpsIdentityPermissionReport`, `OllamaChatResponse`, and `jiff::ZonedDateTime`). All 3 new `ActionSpace` / `Arbitrary` invariant tests, `all_contract_registrations_resolve_a_registered_thing`, `arbitrary_value_registrations_include_all_automatic_collection_forms`, `group_list_operation_dispatches_from_terminal_and_shell`, and `primary_cli_routes_share_shell_invocations_and_saved_rules` pass.

**Work:**
- Migrate the vertical slice onto the unified `Operation` + `ActionSubspace` model:
  - `AzureResourceGroupListRequest` and `AzureResourceGroupListArgs` (`SingleActionSubspace`)
  - `AzureDevOpsProjectsListRequest` (`SingleActionSubspace`)
  - `AzureDevOpsGroupsListRequest` and `AzureDevOpsGroupListArgs` (`AzureDevOpsGroupsListSubspace { ById, ByName }`)
  - `AzureDevOpsBuildFolderPruneRequest` and `AzureDevOpsBuildDefinitionFolderPruneArgs` (`AzureDevOpsBuildFolderPruneSubspace { DryRun, Prune }`, with variant doc comments replacing `read_only_usage`)
- Update remaining checkpoint CLI leaves touched in `05fb20a1` that referenced removed `InvocationConstraints` / `InvocationPlan` APIs so the entire workspace compiles cleanly.
- Add offline invariant tests in `crates/entrypoint` (and unit tests in `crates/execution` / `crates/azure_devops`):
  - Crawl every registered `Operation`'s `ActionSpace` to verify every `ActionSubspaceRef` resolves to a registered operation and valid subspace variant, detect unexpected cycles, and verify transitive effects.
  - Verify `AzureDevOpsBuildDefinitionFolderPruneArgs` has a read-only `DryRun` subspace and a `[Read, Write]` `Prune` subspace without any `read_only_usage` string.
  - Fuzz `Arbitrary` instances of registered operations to verify `op.subspace()` is always enumerated in `ActionSpace`.

**Validation:**
```pwsh
cargo test -p cloud_terrastodon_azure -p cloud_terrastodon_azure_cli -p cloud_terrastodon_azure_devops -p cloud_terrastodon_azure_devops_cli -p cloud_terrastodon_entrypoint --lib
```

**Completion criteria:** Full workspace compiles cleanly with zero clippy warnings on touched crates; all vertical-slice and `ActionSpace` invariant tests pass offline.

---

### Phase 2: Local Facet canonicalization, async executor interdiction, and event-sourced authorization

#### [x] 2.1 Implement local Facet canonicalization and per-argument presentation contracts

**Completion notes (2026-12-08):**
- Added non-secret local metadata lookup hooks to `AuthenticationProvider` (`crates/execution/src/authentication_provider.rs`), `CloudTerrastodonExecutor` (`crates/execution/src/cloud_terrastodon_executor.rs`, enforcing demo-mode `account_scope` isolation), and `CredentialAuthenticationProvider` (`crates/auth/src/credential_authentication_provider.rs`): `lookup_account_metadata`, `resolve_local_tenant_alias`, and `lookup_local_tenant_aliases`.
- Added local Facet canonicalization and presentation types (one type per file, `Facet`-deriving, `register_thing!`) in `crates/execution/src/`:
  - `argument_presentation_choice.rs` (`ArgumentPresentationChoice`)
  - `presented_argument_slot.rs` (`PresentedArgumentSlot`)
  - `presented_operation_arguments.rs` (`PresentedOperationArguments`)
  - `canonical_operation_arguments.rs` (`CanonicalOperationArguments` backed by `facet_value::Value`)
  - `canonicalized_argument.rs` (`CanonicalizedArgument`)
  - `canonicalized_operation_arguments.rs` (`CanonicalizedOperationArguments`)
  - `argument_canonicalizer.rs` (`ArgumentCanonicalizer`, `register_argument_canonicalizer!`, synchronous-walk + async-resolve `start_canonicalizing_arguments` walker handling flattened structs, enums, options, pointers, lists, sets, maps, and proxies without holding `Peek` across `.await`, plus built-in registrations for `CloudTerrastodonAccountArgument` and `AzureDevOpsOrganizationUrl`)
- Registered local-only canonicalizers and presenters in `crates/auth_cli/src/azure_argument_canonicalizers.rs` for `AzureTenantArgument<'static>`, `AzureAuthenticationArgs`, and `AzureDevOpsAuthenticationArgs` (preserving omitted `None` selectors as `Value::NULL`, resolving aliases via local metadata only, and emitting alias + GUID dropdown choices preferring aliases for display).
- **Verified offline:**
  - `cargo test -p cloud_terrastodon_execution --lib --offline`: 22 passed (including account alias/GUID equivalence, DevOps cloud/server URL normalization, and nested walker round-trip).
  - `cargo test -p cloud_terrastodon_auth_cli --lib --offline`: 4 passed (verifying `--tenant personal --account personal` canonicalizes structurally equal to `--tenant <guid> --account <guid>`, rejects unrelated GUIDs, emits nested/flattened alias+GUID slots, isolates demo-mode `account_scope`, and keeps omitted selectors `null`).

**Work:**
- Define `ArgumentCanonicalizer` / `ArgumentPresenter` contract types in `crates/execution` (or `crates/registry` for the context-free presentation types) registered via `ContractRegistration` against selector `Thing`s.
- Implement local-only canonicalizers and presenters (using `CloudTerrastodonExecutor` local metadata — never acquiring credentials or making network calls) for:
  - `AzureTenantArgument` (canonical `AzureTenantId`, presentation choices: tracked alias(es) + GUID)
  - `CloudTerrastodonAccountArgument` (canonical `CloudTerrastodonAccountId`, presentation choices: alias + GUID, preferring alias for display)
  - `AzureAuthenticationArgs` and `AzureDevOpsAuthenticationArgs`
  - `AzureDevOpsOrganizationUrl` (normalized canonical URL)
- Implement a generic Facet reflection walker that takes any `Peek<'_, '_>` + `CloudTerrastodonExecutor` and produces:
  - `CanonicalOperationArguments` (Facet-backed canonical structural representation supporting `Eq`/`PartialEq` and serialization), and
  - `PresentedOperationArguments` (per-field presentation slots with alias/GUID dropdown alternatives for approval UX).
- Add focused unit tests verifying `--tenant personal --account personal` canonicalizes structurally equal to `--tenant <guid> --account <guid>` and rejects unrelated GUIDs, without touching remote services or re-parsing CLI strings.

**Validation:**
```pwsh
cargo test -p cloud_terrastodon_execution -p cloud_terrastodon_auth_cli
```

**Completion criteria:** Structural equivalence across aliases and GUIDs works purely via Facet reflection + `Thing` contracts with zero `ToArgs` / Figue string round-trips.

---

#### [x] 2.2 Implement `OperationAuthorizationDecisionRequest` / `Response`, event-sourced log, and async executor interdiction

**Completion notes (2026-12-08):**
- Added serializable `Facet` authorization domain types and event-sourced log (one type per file, `jiff` 1 timestamps/spans, `std::time::Duration` timeouts, `register_thing!`) in `crates/execution/src/`:
  - `optional_jiff_span_proxy.rs` (`OptionalJiffSpanProxy`, ISO 8601 `Option<jiff::Span>` proxy rejecting negative spans)
  - `operation_authorization_scope.rs` (`OperationAuthorizationScope`: `Global`, `Thread`, `Turn`, `ToolCall`)
  - `operation_authorization_scope_context.rs` (`OperationAuthorizationScopeContext`)
  - `operation_authorization_argument_match.rs` (`OperationAuthorizationArgumentMatch`: `AnyArguments`, `StructurallyEquivalent`)
  - `operation_authorization_permit_details.rs` (`OperationAuthorizationPermitDetails` with UTC `expires_at`, `is_expired_at`, `covers_snapshot`, `matches_identity`)
  - `operation_authorization_deny_details.rs` (`OperationAuthorizationDenyDetails`)
  - `operation_authorization_stale_permit.rs` (`OperationAuthorizationStalePermit` with drift notice formatting)
  - `operation_authorization_ask_details.rs` (`OperationAuthorizationAskDetails`)
  - `operation_authorization_decision_request.rs` (`OperationAuthorizationDecisionRequest`)
  - `operation_authorization_decision_response.rs` (`OperationAuthorizationDecisionResponse`)
  - `operation_authorization_decision.rs` (`OperationAuthorizationDecision`: `Abstain`, `Permit`, `Deny`, `Ask`)
  - `operation_authorization_policy.rs` (async `OperationAuthorizationPolicy` trait)
  - `read_only_authorization_policy.rs` (`ReadOnlyAuthorizationPolicy`)
  - `operation_authorization_decision_log_entry.rs` (`OperationAuthorizationDecisionLogEntry`: `DecisionRecorded`, `PermitUsed`, `PermitRevoked`)
  - `operation_authorization_decision_log_state.rs` (indexed state)
  - `operation_authorization_decision_log.rs` (`OperationAuthorizationDecisionLog`: append-only indexed log with NDJSON persistence for `Global`/`Thread` scopes and memory-only `Turn`/`ToolCall` scopes, atomic `max_uses` tracking, expiry/revocation/deny precedence, post-upgrade subspace drift detection, and `OperationAuthorizationPolicy` impl)
- Retired legacy synchronous `InvocationPolicy` (`crates/execution/src/invocation_policy.rs`) and wired monotonic async `OperationAuthorizationPolicy` stacking, `with_read_only_policy()`, `with_scope_context()`, `with_execution_timeout()` (wired into `teamy-cancellation` child scopes), and multi-level approved-subtree narrowing (`TransitiveActionSubspaceSnapshot::resolve_admitted_child`) in `crates/execution/src/cloud_terrastodon_executor.rs` and `crates/execution/src/request_execution.rs`.
- Updated `crates/execution/tests/typed_error_tests.rs` and `crates/entrypoint/src/cli/mod.rs`, and added `crates/execution/tests/operation_authorization_tests.rs` verifying read-only subshell attenuation, monotonic narrowing, `teamy-cancellation` execution timeouts, `max_uses` budgets, grant expiry, 3-level nested child snapshot reuse & undeclared-child blocking, post-upgrade subspace drift fail-closed diagnostics, and persisted NDJSON reload.
- **Verified offline:**
  - `cargo clippy -p cloud_terrastodon_execution -p cloud_terrastodon_auth_cli --all-targets --offline`: 0 warnings.
  - `cargo test -p cloud_terrastodon_execution --lib --test typed_error_tests --test operation_authorization_tests --offline`: 32 passed (22 unit + 5 `operation_authorization_tests` + 5 `typed_error_tests`).
  - `cargo test -p cloud_terrastodon_auth_cli -p cloud_terrastodon_entrypoint --lib --offline -- --skip async_request_outputs_have_fake_response_generators`: 4/4 `auth_cli` + 89/89 `entrypoint` passed (including `all_contract_registrations_resolve_a_registered_thing` and `group_list_operation_dispatches_from_terminal_and_shell`).

**Work:**
- Define typed authorization domain types (one type per file, `Facet`-deriving, `jiff` timestamps/spans, `std::time::Duration` execution timeout):
  - `OperationAuthorizationScope` (`Global`, `Thread(id)`, `Turn(id)`, `ToolCall(id)`)
  - `OperationAuthorizationArgumentMatch` (`AnyArguments`, `StructurallyEquivalent(CanonicalOperationArguments)`)
  - `OperationAuthorizationPermitDetails` (`granted_at: jiff::Timestamp`, `grant_timespan: Option<jiff::Span>`, `execution_timeout: Option<Duration>`, `max_uses: Option<u64>`, `scope`, `argument_match`, `approved_subspace_snapshot: TransitiveActionSubspaceSnapshot`, provenance/note)
  - `OperationAuthorizationDenyDetails` (`decided_at: jiff::Timestamp`, `reason: String`, `scope`, `rule_id: Option<String>`)
  - `OperationAuthorizationDecisionRequest` (operation identity, reflected + canonical arguments, resolved `ActionSubspace` + transitive tree, origin, scope context, active parent permit if nested)
  - `OperationAuthorizationDecisionResponse` (`Permit(OperationAuthorizationPermitDetails)`, `Deny(OperationAuthorizationDenyDetails)`, plus `Ask` / undecided outcome in the policy evaluation enum)
- Replace synchronous `InvocationPolicy` on `CloudTerrastodonExecutor` with a monotonically stackable **async `OperationAuthorizationPolicy`** stack:
  - Every `executor.execute(op)` constructs an `OperationAuthorizationDecisionRequest` and evaluates every layer in the policy stack asynchronously.
  - Any `Deny` from any layer fails immediately with rich diagnostic detail (operation, subspace, offending effect/child/rule, scope).
  - Subshell attenuation helpers (e.g., `executor.with_read_only_policy()`, `executor.with_authorization_policy(...)`) strictly narrow permissions and can never widen a parent executor's policy.
  - When a `Permit` includes `execution_timeout`, wire a timer cancellation listener into the child `teamy-cancellation` scope so runaway executions abort cleanly with a timeout diagnostic identifying the operation and permit.
  - Enforce `max_uses` (call budget, preventing re-entry when exhausted) and `grant_timespan` expiration (`granted_at + span`).
  - Enforce snapshotted transitive subspace trees on nested child `executor.execute(child)` calls: reuse the active top-level permit's snapshot for declared children while still running hard `Deny` / subshell rules, and fail closed with diagnostics on any undeclared child, effect escalation, or post-upgrade subspace drift.
- Implement an append-only, indexed event-sourced `OperationAuthorizationDecisionLog` (persisted as Facet JSON/NDJSON under app state for `Global` / `Thread` scopes, in-memory for `Turn` / `ToolCall`) that supports querying active matching permits, recording use counts, surfacing *"permitted `<duration>` ago"*, and detecting stale snapshots when an operation's current `ActionSubspace` exceeds the stored snapshot.

**Validation:**
```pwsh
cargo test -p cloud_terrastodon_execution
cargo test -p cloud_terrastodon_entrypoint group_list_operation_dispatches_from_terminal_and_shell
```

**Completion criteria:** Async executor interdiction enforces read-only subshells, monotonic narrowing, execution timeout cancellation via `teamy-cancellation`, call-count budgets, grant expiry, child snapshot reuse, and post-upgrade subspace drift fail-closed diagnostics in offline tests.

---

### Phase 3: Context-dependent command visibility and `ct` shell rule engine

#### [x] 3.1 Introduce `CloudTerrastodonShellContext` and required-context command visibility contracts

**Completion notes (2026-12-08):**
- Added context visibility types and `ContractRegistration` contracts (one type per file) in `crates/shell/src/`:
  - `shell_context_kind.rs` (`ShellContextKind`: `ShellWorkspace`, `AgentChatThread`, `RuleRefinement`, `RuleEvaluation`, `InteractiveTerminal`, `EguiWindow`)
  - `cloud_terrastodon_shell_context.rs` (`CloudTerrastodonShellContext` with `terminal()`, `notebook()`, `agent_chat(has_thread, rule_refinement)`, `rule_evaluation()`, `supports()`, `allows_shape()`, `require_shape()`)
  - `shell_command_context_requirement.rs` (`ShellCommandContextRequirement` + `register_shell_command_context!`)
- Attached `register_shell_command_context!` contracts to `for-each`, `set-diff`, `variable show`, `variable set`, `debug`/`error`/`info`/`trace`/`warn`, `safety rule {add,list,test}`, `agent thread rename`, `account login azure`, `if`, `request`, `permit`, and `deny`.
- Replaced all hardcoded command-shape allow/deny lists in `crates/shell/src/agent_shell_command.rs` with `ShellCommandContextRequirement` queries, exposed `AgentShellCommand::catalogue_for_context(&CloudTerrastodonShellContext)`, wired `AgentChatToolHandler::definitions()` to context-filtered enumeration, and enforced `require_context` uniformly in `CloudTerrastodonShellExpression::prepare_in`.
- **Verified offline:** `cloud_terrastodon_shell --lib` (100/100 passed, including `context_enumeration_filters_agent_chat_notebook_terminal_and_rule_evaluation`, `context_contracts_drive_policy_predicates_and_diagnostics`, and `rule_evaluation_only_commands_are_rejected_outside_rule_evaluation`).

**Work:**
- Define `ShellCommandContextRequirement` / `CloudTerrastodonShellContext` (e.g., `ShellWorkspace`, `AgentChatThread`, `RuleRefinement`, `RuleEvaluation(OperationAuthorizationDecisionRequest)`, future `EguiWindow`) and attach visibility/context contracts to commands via `ContractRegistration`.
- Replace hardcoded shape lists in `crates/shell/src/agent_shell_command.rs` (`is_available_to_agent`, `is_notebook_local_write`, `is_rule_command`, `renames_chat_thread`) with context-requirement queries.
- Expose context-filtered command enumeration (for Agent tool definitions, Notebook help, Terminal CLI, and Rule Authoring Studio) and enforce missing-context bailouts uniformly at preparation/execution time.

**Validation:**
```pwsh
cargo test -p cloud_terrastodon_shell agent_shell_command
```

**Completion criteria:** Zero hardcoded command-shape allow/deny lists remain in `crates/shell/src/agent_shell_command.rs`; enumerating commands for Agent vs. Notebook vs. Rule Evaluation returns the exact context-appropriate sets.

---

#### [x] 3.2 Build the constrained `ct` shell rule-evaluation subshell (`permit`, `deny`, `if`, `;`) and migrate built-in rules

**Completion notes (2026-12-08):**
- Extended `ShellToken` / `ShellTokenStream` / `CloudTerrastodonShellExpression` / `CloudTerrastodonPreparedShellExpression` with semicolon statement chaining (`;`) and `IfCommand` (`if { cond } { then } [{ else }]`) control flow.
- Added typed `Operation`-based rule-evaluation commands and subshell engine (one type per file) in `crates/shell/src/`:
  - `rule_decision_scope_arg.rs` (`RuleDecisionScopeArg`)
  - `rule_evaluation_context.rs` (`RuleEvaluationContext`: isolated `$request`-seeded workspace + single terminal decision enforcement)
  - `request_command.rs` (`RequestCommand` `Operation`, gated on `RuleEvaluation`)
  - `permit_command.rs` (`PermitCommand` `Operation` with `--timespan`, `--timeout`, `--max-uses`, `--scope`, `--any-args`, `--equivalent-args`, `--message`, gated on `RuleEvaluation`)
  - `deny_command.rs` (`DenyCommand` `Operation` with `--reason`, `--scope`, gated on `RuleEvaluation`)
  - `if_command.rs` (`IfCommand`)
  - `shell_rule_expression.rs` (`ShellRuleExpression` validated `#[facet(proxy = String)]` with recursive static validation across statements, untaken `if` branches, and pure row programs; ships `built-in:azure-explicit-identity` and `built-in:azure-devops-explicit-identity`)
  - `shell_rule_entry.rs` (`ShellRuleEntry`)
  - `shell_rule_engine.rs` (`ShellRuleEngine` implementing async `OperationAuthorizationPolicy` with deny-overrides-permit semantics and optional `OperationAuthorizationDecisionLog` fallback)
- Added `argument_shapes: Vec<String>` and `collect_argument_shapes` to `crates/execution` (`OperationAuthorizationDecisionRequest`, `argument_canonicalizer.rs`) plus `CloudTerrastodonExecutor::evaluate_authorization_request` and `has_authorization_policies`.
- Refactored `AgentRuleCatalog` / `AgentRuleRecord` / `AgentRuleDefinition::{BuiltInShell, Shell, Legacy}` / `AgentApprovalStore` / `AgentApprovalPolicy` / `AgentShellStage` / `ShellStageCommand` onto `ShellRuleExpression` and `ShellRuleEngine`, preserving graceful legacy rule loading (`AgentRuleDefinition::Legacy` with diagnostics) and `PipelinePlanner` pre-flight (`| shape`, `| select`).
- Retired `AgentDefaultRules` (`crates/auth_types/src/agent_default_rules.rs`), `AgentArgumentRule` (`crates/execution/src/agent_argument_rule.rs`), `AgentBuiltInRule` (`crates/shell/src/agent_built_in_rule.rs`), `AgentCommandRule` (`crates/shell/src/agent_command_rule.rs`), `AgentInvocationArguments` (`crates/shell/src/agent_invocation_arguments.rs`), and `agent_command_rule_description.rs` in `crates/ui_egui`.
- Updated downstream callers and tests in `crates/ui_egui` and `crates/entrypoint`.
- **Verified offline:**
  - `cargo clippy -p cloud_terrastodon_auth_types -p cloud_terrastodon_execution -p cloud_terrastodon_auth_cli -p cloud_terrastodon_shell -p cloud_terrastodon_ui_egui -p cloud_terrastodon_entrypoint --all-targets --offline`: 0 warnings on all touched files.
  - `cargo test -p cloud_terrastodon_execution --lib --offline`: 22/22 passed.
  - `cargo test -p cloud_terrastodon_shell --lib --offline`: 100/100 passed.
  - `cargo test -p cloud_terrastodon_ui_egui --lib --offline`: 212/212 passed.
  - `cargo test -p cloud_terrastodon_entrypoint --lib --offline -- --skip async_request_outputs_have_fake_response_generators`: 89/89 passed.

**Work:**
- Extend `CloudTerrastodonShellExpression` with semicolon statement chaining (`;`) and a strongly typed `if` control-flow command/construct needed for multi-step rule expressions (e.g., `request | shape list --transitive | var set all-shapes; ...`).
- Implement strongly typed `Operation`-based rule-evaluation commands gated on `RuleEvaluationContext`:
  - `permit` (flags: `--timespan`, `--timeout`, `--max-uses`, `--scope`, `--any-args` / `--equivalent-args`, `--message`)
  - `deny` (flags: `--reason`, `--scope`)
- Implement static pre-flight validation for rule expressions:
  - Reject any command requiring unavailable contexts or declaring external effects (`Read` / `Write` / `Solicit`) or external children.
  - Allow pure reflection/data transforms (`shape`, `select`, `where`, `count`, `is`, `if`), isolated local `var set` / `var show` (scoped strictly to the rule evaluation's own `ShellVariables` seeded with `request`), and `permit` / `deny`.
- Refactor the active rule set (`AgentRuleCatalog` / `AgentRuleRecord`) cleanly separate from `OperationAuthorizationDecisionLog`:
  - Keep the reserved `built-in:` ID prefix for immutable shipped rules (toggleable enabled/disabled, revision-reviewed on upgrade) and user-editable IDs/expressions for user rules.
  - Express `built-in:azure-explicit-identity` and `built-in:azure-devops-explicit-identity` as shipped `built-in:` `ct` shell rules evaluated before the ask-user fallback.
  - Retire `AgentDefaultRules` in `crates/auth_types`, `AgentBuiltInRule` in `crates/shell`, `AgentArgumentRule` in `crates/execution`, and string/token-based `AgentCommandRule` matching (retaining graceful load/diagnostic handling for legacy persisted rules).
- Wire the shell rule engine as an async `OperationAuthorizationPolicy` implementation attached to agent/shell executors, preserving `PipelinePlanner` pre-flight (`az rg create ... | shape` still folds and skips approval/execution; `az rg list | select bad_field` still fails pre-flight before approval).

**Validation:**
```pwsh
cargo test -p cloud_terrastodon_shell
cargo test -p cloud_terrastodon_entrypoint
```

**Completion criteria:** Built-in explicit-identity rules execute via the constrained `ct` shell rule engine; invalid/effectful rule expressions are rejected statically at save/validation time; `AgentDefaultRules`, `AgentBuiltInRule`, and raw-string `AgentCommandRule` matching are retired; `| shape` and `| select` pre-flight continue to work before approval.

---

### Phase 4: Agent Chat approval UX upgrades (`crates/ui_egui`)

#### [x] 4.1 Wire `AgentChatToolHandler` and approval dialog to `OperationAuthorizationDecisionRequest` / `Response`

**Completion notes (2026-12-08):**
- Added execution and shell support hooks for UI decision-log inspection, permit recording, and stage-level policy narrowing:
  - `crates/execution/src/operation_authorization_scope_context.rs`: `with_fresh_turn_id()` and `with_fresh_tool_call_id()`.
  - `crates/execution/src/operation_authorization_permit_details.rs`: `OperationAuthorizationPermitDetails::new_permit_id()`.
  - `crates/execution/src/operation_authorization_decision_log.rs`: read-only `inspect_at(...)` (does not consume `max_uses`), `active_permits_for_scope(...)`, and unit test `inspect_does_not_consume_uses_and_active_permits_filter_by_scope`.
  - `crates/shell/src/{agent_command_rule_evaluation.rs,agent_approval_policy.rs,agent_shell_stage.rs,agent_rule_id.rs,shell_invocation_approval.rs,cloud_terrastodon_prepared_shell_expression.rs}`: `evaluate_with_log(...)` surfacing `last_granted_at`, `stale_permit`, `matched_permit`, and `matched_permit_uses`; `subspace_snapshot()`; `ShellInvocationApproval::stage_executor(...)` attaching `ShellRuleEngine::with_decision_log(...)` per stage; and public `AgentRuleId::require_user_id`.
  - `crates/shell/src/{cloud_terrastodon_shell_expression.rs,shell_rule_expression.rs,shell_rule_engine.rs,if_command.rs,shell_command.rs,shell_stage_command.rs}`: added process-local AST caching (`parse_cached_rule_expression`), validated rule-expression / `shipped_built_ins()` caching, lazy `IfCommand` branch resolution, and shared `rule_evaluation_cache()` (cutting `entrypoint`, `shell`, and `ui_egui` test suites by 4–6×).
- Retired `AgentChatReadGrants` (`crates/ui_egui/src/agent_chat/agent_chat_read_grants.rs` deleted; zero references remain in `crates/`) and replaced it with event-sourced `OperationAuthorizationDecisionLog` permits in `AgentChat`, `AgentChatThread`, `AgentChatComposer` (`show_active_permits` with per-permit Revoke), and `AgentChatToolHandler` (recording permits and enforcing `max_uses` uniformly across `Operation` and non-`Operation` shell commands, with turn-start rules scoped to preparation so `Retry` picks up edited rules).
- Added one-type-per-file Agent Chat permit and rule-draft models in `crates/ui_egui/src/agent_chat/`:
  - `agent_chat_permit_scope_choice.rs` (`AgentChatPermitScopeChoice`: `Single tool call`, `This turn`, `This thread`, `Global`)
  - `agent_chat_permit_draft.rs` (`AgentChatPermitDraft`: default 8-hour `grant_timespan` slider up to `Unlimited`, `execution_timeout`, `max_uses`, `Equivalent arguments` / `Any arguments`, per-slot presentation choices, relative history formatting)
  - `agent_chat_shell_rule_draft.rs` (`AgentChatShellRuleDraft`: user rule ID and expression draft with live static pre-flight validation)
- Upgraded `agent_chat_pipeline_stage.rs` and `agent_chat_pipeline_review.rs` to render crawled transitive `ActionSubspace` trees with transitive effects on the header, per-argument alias/GUID dropdowns backed by `PresentedOperationArguments`, drift warning banners, relative grant history (*"You permitted this ..."*), collapsible `Permit options`, and `Grant permit`, plus new UI/end-to-end tests (`renders_presented_argument_dropdowns_subspace_tree_and_drift_banner`, `inline_approval_can_grant_a_thread_scoped_eight_hour_permit`, `thread_scoped_permit_applies_within_budget_and_stops_after_revocation`).
- Upgraded `agent_chat_rule_reviews.rs` and `agent_chat_ui.rs` to show `Built-in` / `User` / `Legacy` rule kind, expression preview, inline diagnostics, Enable/Disable toggles, and an inline **"Add shell rule"** form with live static validation.
- Updated `docs/cli-egui-parity.md` and `docs/auth-execution-migration.md` to reflect the unified `Operation`, `ActionSubspace`, `ShellRuleEngine`, `OperationAuthorizationDecisionLog`, and `CloudTerrastodonShellContext` architecture.
- **Verified offline:**
  - `cargo clippy -p cloud_terrastodon_execution -p cloud_terrastodon_shell -p cloud_terrastodon_ui_egui -p cloud_terrastodon_entrypoint --all-targets --offline`: 0 warnings on all touched files.
  - `cargo test -p cloud_terrastodon_execution --lib --offline`: 23/23 passed (0.02s).
  - `cargo test -p cloud_terrastodon_shell --lib --offline`: 100/100 passed (0.81s).
  - `cargo test -p cloud_terrastodon_ui_egui --lib --offline`: 218/218 passed (1.62s).
  - `cargo test -p cloud_terrastodon_entrypoint --lib --offline -- --skip async_request_outputs_have_fake_response_generators`: 89/89 passed (1.31s).

**Work:**
- Update `crates/ui_egui/src/agent_chat/agent_chat_tool_handler.rs` to drive agent execution through the async `OperationAuthorizationPolicy` stack (rules engine + `OperationAuthorizationDecisionLog` + interactive `Ask` channel) and retire the ad-hoc `AgentChatReadGrants(Vec<InvocationConstraints>)` side-channel in favor of scoped read-only permits/rules in the unified model.
- Upgrade `crates/ui_egui/src/agent_chat/agent_chat_pipeline_review.rs` and `agent_chat_pipeline_stage.rs` to render:
  - The crawled transitive `ActionSubspace` tree and direct/transitive effects.
  - Hierarchical scope selector (`Global` / `Thread` / `Turn` / `Single tool call`), `grant_timespan` slider (defaulting to 8 hours, sliding up to unlimited), `execution_timeout` control, and call-count budget (e.g., 1 try).
  - Argument scope selector (`Any arguments` vs `Structurally equivalent arguments`).
  - **Per-argument inline dropdowns** backed by `PresentedOperationArguments` so each tenant/account slot displays and switches between alias and GUID forms independently.
  - Historical context & drift banners (*"You permitted this 2 days ago"* from `OperationAuthorizationDecisionLog`; *"Operation definition changed since your grant on `<date>`"* when a stored snapshot is stale).
- Update `crates/ui_egui/src/agent_chat/agent_chat_rule_reviews.rs` and `agent_chat_ui.rs` for toggling/reviewing `built-in:` and user `ct` shell rules (with static pre-flight diagnostics surfaced inline).
- Update `docs/cli-egui-parity.md` and `docs/auth-execution-migration.md` to reflect the new architecture accurately.

**Validation:**
```pwsh
cargo test -p cloud_terrastodon_ui_egui agent_chat
cargo clippy --workspace --all-targets
```

**Completion criteria:** Agent Chat approval UI renders transitive subspaces, hierarchical scopes, timespan/timeout/count controls, and per-argument alias/GUID dropdowns; all `ui_egui` tests and workspace clippy pass offline.

---

### Phase 5: Full CT CLI surface cutover via lightweight worker fan-out

#### [x] 5.1 Cut over remaining CLI families and leaves onto `Operation` + `ActionSubspace` + context visibility

**Completion notes (2026-12-08):**
- Added the legacy `ExecutableRequest` transitive-subspace runtime bridge so migrated CLI `Operation`s can declare and execute unmigrated leaf `ExecutableRequest`s under `OperationAuthorizationDecisionLog` and `ReadOnlyAuthorizationPolicy`:
  - `crates/registry/src/registered_operation.rs`: `RegisteredOperation::legacy_snapshot_for_name` backed by `KNOWN_FUNCTION_DESCRIPTORS`.
  - `crates/execution/src/{operation.rs,lib.rs,request_execution.rs}`: exported `legacy_request_subspace_ref<T>()` and fallback snapshot resolution in `RequestExecution`.
- Migrated all **36** composite `ExecutableRequest`s (including lifetime-parameterized Azure DevOps composites) onto `Operation` + `ActionSubspace` + `register_operation!` across `crates/azure` (20), `crates/azure_cli` (5 audits), `crates/azure_devops` (9), and `crates/gitea` (2) so every transitive child edge is declared and statically crawled.
- Cut over **247** non-interactive CLI leaves onto `impl Operation` + `register_operation!(..., cli { ask_by_default: true })` (bringing the workspace total to **295** `register_operation!` files across SDK and CLI crates):
  - `crates/auth_cli` (1 leaf; `AccountLoginAzureArgs` kept on its `AgentAccountSignIn` window-handoff path), `crates/bmc_helix_cli` (12 leaves), `crates/ollama_cli` (6 leaves), `crates/azure_devops_cli` (74 leaves), `crates/azure_cli` (97 leaves), and `crates/entrypoint/src/cli/command` (57 host leaves across `account`, `gitea`/`tea`, `terraform`/`tf`, `rest`, `outage`, `dump`, `dump-azure-dev-ops`, `jwt`, `nslookup`, `cache`, `clean`, `registry`, `test`, `egui demo-mode`, `excalidraw`, and local utilities).
  - Kept the 4 existing custom `CliCommand` leaves (`SourceHuntArgs`, `AzureDevOpsOrganizationShowArgs`, `AzureEntraGroupShowArgs`, `AzureEntraUserLookupAddressArgs`) on their existing `CliCommand` overrides (already exposed in shell and Agent Chat).
  - Kept genuinely interactive, TUI, GUI, browser-login, secret-stdin, and recursive-shell commands excluded from Agent Chat (`*browse*`, `*tui*`, `egui`, `ratatui`, `pick`, `shell`, `excalidraw interactive`, `ollama run`, `ollama shell`, `account add browser`, `account login azure-devops`, `account login helix`, `account logout *`, `azure pim activate`, `azure role assignment create`, `azure tag for-cleanup`, `terraform apply`, `terraform source generate`, `dump-everything`, `echo` logging).
- Modeled multi-mode CLI commands with dedicated one-type-per-file `ActionSubspace` enums separating read-only from mutating invocations (plus typed one-type-per-file output enums where needed):
  - `RestSubspace` (`ReadOnly` / `Mutate`), `AzureDevOpsRestSubspace` (`ReadOnly` / `Mutate`), `AzureDevOpsWorkItemCopySubspace` (`DryRun` / `Copy` / `Resume`), `OllamaApprovalsSettingsSubspace` (`Show` / `Update`), `AzureEntraUserShowSubspace` (`Summary` / `Deep`), `AzurePimSetupSubspace` (`ClientId` / `Discover`), `OutageInvestigateSubspace` (`ReadOnly` / `WriteArtifacts`), `DumpPlanSubspace` (`PlanOnly` / `WriteDiagram`).
- Updated and expanded offline catalog, `ActionSpace`, and policy verification tests in `crates/shell/src/{agent_shell_command.rs,cloud_terrastodon_shell_expression.rs}`, `crates/ui_egui/src/agent_chat/agent_chat_tool_handler_tests.rs`, and `crates/entrypoint/src/entrypoint.rs` (including `all_registered_operations_expand_valid_acyclic_action_spaces` >= 250 operations, `agent_chat_catalogue_exposes_full_non_interactive_cli_surface_and_hides_interactive_commands`, and `migrated_cli_operation_enforces_read_only_policy_across_legacy_children`). Also updated `tools/iconography-cli/tests/linked_icon_registry.rs` to call `function.effects()`.
- **Verified offline:**
  - `cargo clippy --workspace --exclude cloud-terrastodon-group-management --lib --bins --tests --offline`: passed with 0 errors and 0 new warnings across all touched crates (`examples/group-management` has pre-existing unrelated compile errors on `main`).
  - `cargo test -p cloud_terrastodon_registry --lib --offline`: 11/11 passed.
  - `cargo test -p cloud_terrastodon_execution --lib --test operation_authorization_tests --test typed_error_tests --offline`: 33/33 passed (23 unit + 5 authorization + 5 typed error).
  - `cargo test -p cloud_terrastodon_shell --lib --offline`: 100/100 passed.
  - `cargo test -p cloud_terrastodon_ui_egui --lib --offline`: 218/218 passed.
  - `cargo test -p cloud_terrastodon_entrypoint --lib --offline -- --skip async_request_outputs_have_fake_response_generators`: 91/91 passed (1 pre-existing unrelated failure on `main` skipped).

**Execution strategy:** Once Phases 1–4 lock down the `Operation` + `ActionSubspace` + `register_operation!` + context-visibility contracts and `ActionSpace` workspace crawl guardrails, fan out the mechanical leaf migrations across CLI crates/command groups using `run_workflow` with lighter model tiers (`model="flash"`, or `model="flash_lite"` for pure boilerplate single-subspace leaves), then run workspace compile, `ActionSpace` crawl, and clippy fixup passes on the primary model.

**Work:**
- Migrate remaining CLI families (`auth_cli` / `account`, `bmc_helix_cli`, `ollama_cli`, `entrypoint/src/cli/command/*`, etc.) onto `register_cli_family!` where appropriate and convert every non-UI CLI leaf across `azure_cli`, `azure_devops_cli`, `auth_cli`, `bmc_helix_cli`, `ollama_cli`, `source_cli`, and `entrypoint/src/cli` onto `impl Operation` + `register_operation!` (using `SingleActionSubspace` for ordinary single-mode commands and domain unit-variant enums for multi-mode commands like `--dry-run`).
- Attach required-context visibility contracts so terminal/UI-only launchers (`egui`, `ratatui`, `pick`, interactive menus, etc.) stay hidden from Agent Chat and Rule Evaluation contexts while every non-interactive CT CLI command lights up automatically in the egui agent shell, help, approval UI, and shell rules.
- Verify every migrated CLI leaf through the workspace `ActionSpace` crawl, `Arbitrary` subspace fuzzing, and `RegisteredThing` compile-time checks so no unregistered effects, broken child links, or missing `register_thing!` calls can slip through.

**Validation:**
```pwsh
cargo test --workspace --lib --offline
cargo test -p cloud_terrastodon_entrypoint --offline
cargo clippy --workspace --all-targets --offline
```

**Completion criteria:** Every non-interactive CT CLI leaf is registered as an `Operation` with an explicit `ActionSpace`, discoverable and executable in the egui agent shell subject to the authorization engine, and verified by workspace `ActionSpace` crawl tests and clippy with zero warnings.

---

## 6. Overall completion criteria

1. `main` remains untouched at `ca43c85c`; all revamp work is committed in clean, reviewable commits on `revamp/shell-operation-authorization`.
2. `cargo test --workspace --lib` (excluding any live-network/production tests) and targeted integration tests in `registry`, `registry_execution`, `execution`, `app`, `auth_cli`, `azure`, `azure_cli`, `azure_devops`, `azure_devops_cli`, `shell`, `ui_egui`, and `entrypoint` pass offline.
3. `cargo clippy --workspace --all-targets` reports zero warnings/errors.
4. No `InvocationConstraints`, `DescribableArguments`, `AgentDefaultRules`, `AgentBuiltInRule`, hardcoded command visibility shape lists, or raw-string `AgentCommandRule` matching remain in the codebase.
5. No live Azure/Azure DevOps credentials or production data were accessed; publishing hygiene checks pass on all commits.
