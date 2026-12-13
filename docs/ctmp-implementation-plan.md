# Cloud Terrastodon Mod Protocol implementation plan

**Status** — Completed locally on 2026-12-13 through batch 8. Q1–37 confirmed.
**Branch** — `feature/ctmp`, based on `revamp/shell-operation-authorization` at `79292170` (includes teamy-cancellation 0.8.5).
**Verified revisions** — CT `282727f5` and `c7c86caf`, Transcriber `5cda6a6`, TTS `c5502b5`, local Vox `db3d7b4e`. See [Using mods](ctmp.md) and [the verification script](../tools/test-ctmp.ps1). All three applications are on local `feature/ctmp` branches. No publish, push or installation over existing tools.

**Final run** — Built CT and both companion executables with `cargo build --locked --offline` using Windows CUDA 13.3 for the companions. Built the full host in the existing D: companion target with incremental compilation disabled. CT SHA-256 starts with `4937cd3a`. Cold native startup listed 11 unpermitted built-ins. Shell help reported its disabled owner until the exact shell build was permitted and activated. Both freshly packaged companions passed standalone help and export with only their package directory and Windows on PATH. TTS still reports SAPI linker export warnings. Vox emits manifest lint warnings.

Ran `./tools/test-ctmp.ps1 -Companions $companions -Scratch $scratch -BuiltHost $ct` with the staged directories and rebuilt host. **25 top-level tests passed** across six targets. Three contract and PE checks, three store lifecycle tests, one entrypoint registration test, three isolated admission and notebook tests, four headless egui tests and eleven shell tests passed. The runner creates fresh local profiles and uses synthetic fixture values. The tests exercised egui through headless frames and did not contact Azure, load speech models or use a live agent service.

**Follow-up outside this plan** — Additional runtime codecs need separate approval and disclosure checks. The runtime proof covers status. The offline proof covers both companions. Addressable table views cover the resource-group route and provider contributions. Retain local path dependencies until a separate release decision.

## What the first milestone proves

With Teamy Transcriber and Teamy TTS stopped, register both packaged executables while the CT application is closed. On first launch, run `help list` in a notebook and follow the disabled-command error to Mods. Permit and activate the shell and both companions. The same notebook now lists their active commands. Change the active selection from another terminal and verify the next query reflects it. Validate a pipeline over a result type CT has never compiled, without running its producer. Repeat with an independently authored third mod and an unchanged CT binary.

**Milestone one ends after batches 1–6.** The Mods management page belongs here. The full-plan goal supersedes the earlier stopping point. Continue into UI composition and routing (7) and the first authorized Vox round trip (8). Future voice automation is outside this goal. Do not wait for an LLM, a device, a running provider, frontier sign-in or a Weavy design to prove offline discovery.

### Maintaining this plan

Use [ ] for pending, [~] for started, [x] for verified and [!] for blocked. Update each heading and put completion evidence directly below it. Include affected repositories, revisions, exact checks and results, unresolved risks and the next safe step. On a block, record the failing evidence and unblock condition. Update decisions in place when superseded. Keep this file with the work through context resets.

Read [AGENTS.md](../AGENTS.md) and each companion's instructions before editing. Inspect Git status and preserve other work. For ambiguous dictation or design intent, consult the original session journals in `D:\OneDrive\Documents\Transcripts` and the December 12 Teamy Transcriber export. Use the confirmed Q1–37 decisions here where they supersede brainstorming. Do not use those journals as test data. Keep coherent review batches across repositories and record the corresponding revisions here. Use the existing target directory. Stop for the user on disk exhaustion. Inspect tests before running them. Cargo offline mode controls dependency fetching only. Use isolated local configuration and synthetic data, without production accounts, transcripts or recordings.

## Agreed behavior

### One registry, several consumers · Q1–9, Q13–16, Q26, Q34

- One process may provide several independently selectable mods. Give CT's own shell, Azure, Azure DevOps, Ollama and other families logical mod IDs from the outset. Retain Linkme for compiled registrations. CT owns the combined catalogue. A runtime descriptor carries data, never a fabricated static Facet shape, executable adapter or permission.
- Register the whole CLI surface by default, including interactive commands. An operation may reject an unsupported context. Keep discovery, context eligibility, version permission, operation approval and disclosure of results distinct. Preserve the isolated rule-evaluation context. No OS shell escape, arbitrary executable path or generic RPC tool for agents.
- Native CT dispatch and the composed shell consume the same definitions. Direct `ct mod list` always reaches CT management. Direct `ct az subscription list` retains its existing native policies. Inside `ct shell "az subscription list"`, notebooks and agent calls, each stage needs its contributing mod active. `select` needs the shell mod. Agent calls additionally need the applicable operation permissions. A nested command cannot turn a shell request into trusted native dispatch.
- Expose all mod management operations to notebook expressions and agents through the same typed CLI registrations, including permission changes. Apply the current policy to the proposed change before any mutation. Deny by default. An agent can propose a specific change for **Approve once**. That approval covers one management invocation. A resulting version permit may persist without granting the agent permission to repeat the mutation. Support explicitly configured persistent or broad rules. Ship no blanket allow rule. This supersedes the native-only mutation proposal.
- Use ordinary advertised command trees. Examples are `teamy-tts` with alias `tts`, `teamy-transcriber` with alias `transcriber`, and `azure` with alias `az`. No mandatory mod prefix or double-colon command grammar. Resolve aliases to the same canonical operation and grant. Preserve the optional shell `ct` prefix as parser syntax. Unify the two existing `echo` definitions around a registered CLI operation, preserving meaningful pipeline input/output.
- Registration and help work headlessly. The companion's install subcommand delegates to CT's registration logic. CT also accepts an executable directly. Neither path requires the target GUI or daemon to be running. Reading metadata never launches a candidate. Managed file locations stay host-side.

### Types and contracts · Q2, Q10–14, Q23–24

- CTMP lives in a lightweight, independently consumable crate in this workspace. Keep Azure, egui and CT application startup out of it. Use Figue for general CLI reflection, Facet for owned versioned metadata, Vox and Phon for transport and wire schemas. CT owns policy, composition and execution. Reuse existing reflection before adding upstream Figue work.
- A Thing has an owning mod ID and a unique exported name, e.g. `teamy-transcriber::TranscriptId`. Rust source paths and module moves do not alter that identity. No mandatory V1 suffix. A breaking semantic change with unchanged representation needs a new name such as `TranscriptIdV2`. References to another mod's Things retain that owner's ID. Check structural compatibility separately. Two newtypes wrapping the same scalar remain distinct.
- Export nested records, identifiers, enums, collections and intermediate results reachable from operations. Preserve field names as the shell sees them, skipped/sensitive field rules and explicit domain identity. A Phon schema alone can collapse transparent wrappers. Keep operation inputs, outputs, effects, argument constraints, context requirements and CLI spellings linked to the same registration.
- Give no result, known structured output and unavailable output metadata distinct representations. Allow migration of custom or streaming outputs. Unknown metadata cannot establish successful static validation. The complete CLI stays in the version's inventory during migration.

### Version lifecycle · Q17–22, Q25–29, Q33, Q35–36

| Fact | Invariant |
| --- | --- |
| Known | CT remembers a version's embedded contract and build identity independently of its presence and permission. |
| Present | A location contains the matching executable and declared dependency inventory. Missing, changed or unverifiable files cannot satisfy this check. |
| Permitted | A revocable decision covers this exact mod version and build. Multiple versions may be permitted. New builds, including built-ins after a CT update, start unpermitted. |
| Selected | A map keyed by mod ID holds zero or one selected version per ID. Disablement clears selection independently of revocation. |
| Active | Only a matching present, permitted selection in a valid catalogue contributes executable routes. Provider liveness is a separate observation. |
| Invocation | Check principal, context, provider, mod version, canonical operation, contract, arguments and effects at the call boundary. A version permit alone grants no operation. |

**Upgrade example.** Permit and select A. If an in-place update replaces it with B, remember the selection and permit for absent A. Suspend execution. Discover B as present and pending even when its release label is unchanged. Never silently substitute B. Automatically resume A when its exact executable and dependency inventory return, provided it remains selected and permitted and catalogue validation succeeds. Disablement, revocation, replacement selection or a new conflict prevents automatic resumption. Upgrading and revoking A are distinct actions. A managed A remains usable when its original source updates to B.

**Conflict example.** An active shell provides `select`. Another permitted mod claims that command or alias. Validate the complete proposed selection before publishing. Reject a conflicting activation, identify both owners and retain the working catalogue. A ten-row change with one conflict changes nothing, including grants in a combined permit-and-activate action. Support an explicit atomic replacement that deselects one and selects the other. This supersedes global lockout, automatic disabling and unconditional built-in precedence. Inactive advertisements cannot reserve names.

**Fresh launch.** No mods start enabled or permitted. The native management CLI and egui Mods page stay reachable. Shell help itself requires the shell mod. The host can recognize a disabled command to explain why it failed. For example, show “Found `help`, but the shell mod is disabled” with **Open Mods** focused on the owner. Opening the page changes no permissions. Reserve “unknown command” for genuinely unknown paths.

**Version visibility.** Only active versions supply shell help. Q35 supersedes Q20's suggestion to include unpermitted builds in the default list. Use the inventory for inactive-version inspection and disabled-command diagnostics. A second build cannot add commands to, or change the help for, the active build. An offline process with a present, permitted, selected build still contributes help.

## Milestone one · Q32

Checks below are planned, run from this repository unless marked otherwise. Existing tests are regression anchors. Add focused checks for the new behavior and record their actual names and outcomes here. Examples using `ct` denote the native Cloud Terrastodon CLI. The Cargo binary is `cloud_terrastodon`. Proposed mod commands are acceptance examples.

### [x] 1.1 Extract reusable execution contracts

**Evidence** — CT starts at plan commit `2e3dc30e`, TTS at `696c15c`, Transcriber at `b506326`. The user requested a local commit of existing Studio transcript work on main. The clean primary checkout now uses `feature/ctmp` at that commit. The temporary CTMP worktree was removed. Use a shared build cache on the larger drive, with dev and test debug information disabled for the local validation builds.

**Evidence** — The shared registry now owns ExecutionFuture, ProviderOperation and the common action-space builder. The injected Service stays in the provider. Native auth and session adapters stay with CT. `cargo tree --locked --offline -p cloud_terrastodon_registry --depth 1` and the CTMP graph have no cloud services or GUI. The independent `--test provider_operation`, execution_contract_tests `authentication_rebinding_preserves_partitioned_reuse_dependencies_and_cancellation` and both entrypoint tests below passed. The native executor still depends on native auth types. The extraction establishes a service-independent boundary for consumers.

Trace [Operation](../crates/execution/src/operation.rs), [CliCommand](../crates/app/src/cli_command.rs), [AuthenticationProvider](../crates/execution/src/authentication_provider.rs) and [execution dependencies](../crates/execution/Cargo.toml). The blanket CLI implementation already derives output from `Operation::Output`. Keep it. Separate generic operation registration from concrete service selectors, session handling and canonicalization in execution and auth_types. Keep cancellation, principal and account isolation, cache partitioning, action spaces and authorization intact. Provide registration points for service adapters. No credential bytes in exported metadata.

**Verify** — Check the shared crate dependency graph with `cargo tree --locked -p cloud_terrastodon_registry` and repeat for the extracted crates. Build an independent consumer without cloud service types, UI or the application. Run `cargo test --locked --offline -p cloud_terrastodon_entrypoint --lib all_registered_operations_expand_valid_acyclic_action_spaces`. Verify scoped auth and cancellation with existing offline tests.

### [x] 1.2 Unify the command catalogue

**Evidence** — One EchoCommand now returns the pipeline value on both surfaces. This changes standalone echo from logging to rendered output. The shell catalogue resolves logical ownership including the Azure DevOps compatibility mount. `catalogue_reflects_aliases_and_requires_explicit_registration` and `parses_bare_and_ct_prefixed_commands` passed. The entrypoint registration test, standalone echo, cold shell diagnostics and active help checks passed. Native routes use the linked leaf inventory and merge aliases by shape.

Start at [native composition](../crates/entrypoint/src/cli/mod.rs), [shell CLI source](../crates/shell/src/shell_cli_source.rs) and [agent catalogue](../crates/shell/src/agent_shell_command.rs). Reconcile native-only and shell-only leaves, including `echo`. Attach ownership once. Preserve context-specific availability and interactive restrictions. Distinguish advertised commands from callable commands in existing catalogue tests.

**Verify** — Run `cargo test --locked --offline -p cloud_terrastodon_entrypoint --lib all_contract_registrations_resolve_a_registered_thing` and `cargo test --locked --offline -p cloud_terrastodon_shell --lib parses_bare_and_ct_prefixed_commands`. Exercise native vs shell permissions, aliases, pipeline echo and the empty selection case. Prove no duplicate operation registration.

### [x] 2.1 Export CTMP metadata from the linked registry

**Evidence** — `cargo test --offline --locked -p cloud_terrastodon_ctmp` passed all three initial integration tests. The owned graph preserves nested names, explicit sharing, source moves and hidden fields. Independent rain and probe fixtures export linked operations. CTMP shares ShellContextKind with the host. Required contexts propagate down a command tree during resolution and discovery. The targeted shell run passed 11 tests including `help_inherits_provider_contexts`. The live notebook test checked projections.

Build a versioned manifest for one provider with one or more mods. Include protocol compatibility, identities, types, operations, command metadata and dependency inventory. Reuse [nested shape traversal](../crates/registry/src/registered_shape.rs) and [operation contracts](../crates/registry/src/registered_operation.rs). Keep runtime constructors and machine-local state in their owner process.

**Verify** — Round-trip a typed multi-mod fixture. Test independent modules with the same short type name, transparent IDs, deliberate cross-mod references, missing references, incompatible contracts and reordered declarations. Verify moving a source file preserves an exported identity.

### [x] 2.2 Package and inspect executables

**Evidence** — The Windows packager reads a trusted post-link export, hashes named DLLs, embeds RCDATA and independently parses bytes with object. The PE test rejects missing, truncated and damaged metadata and compares the extracted contract. The test uses a copied executable. The independently packaged rain-gauge fixture recorded zero launches in the live notebook test. The lifecycle fixture exercises independent IDs in one executable.

After linking, run the trusted build artifact's registry exporter in the packaging workflow. Embed the result as a Windows resource before signing. Compute the final executable digest externally after embedding and any signing. Avoid a self-referential digest. Use the actual linked registrations. A normal build script runs too early to inspect them. Keep install-time inspection static and validate version and bounds before accepting metadata.

**Verify** — Compare exported and independently extracted metadata. Inspect a test executable that records any launch and prove zero launches. Reject missing, malformed, unsupported and inconsistent metadata without disturbing other registrations. Demonstrate one provider exposing two mods independently.

### [x] 3.1 Migrate Teamy Transcriber and Teamy TTS

**Local revisions** — Teamy Transcriber `5cda6a6` and Teamy TTS `c5502b5` on feature/ctmp. Both retain their standalone flows. Only model show has a registered typed result in each companion. All other leaves remain in the reflected inventory with unavailable metadata pending migration.

**Evidence** — Both companions passed `cargo check --offline --locked` and `cargo build --offline --locked` with default native features, CUDA 13.3 and temporary build outputs under D:/Repos/.ctmp-companions. TTS reported existing SAPI linker export warnings. During offline lockfile resolution only, Cargo's 14-day age rule was relaxed for the already cached Teamy releases using CARGO_RESOLVER_INCOMPATIBLE_PUBLISH_AGE=allow. Both use Facet rc.11, Figue rc.10, cancellation 0.8.5, matching CT. Transcriber also uses tracing 0.3.1. The local CTMP and registry paths refer to the D: checkout. The staged Transcriber passed standalone help and packaging with 13 groups and three CUDA DLLs. Its model report exports exists as core::bool. No user installation changed.

In each companion, adapt `src/cli/mod.rs` and its leaves to CT's shared registrations. Export all commands. Migrate both `model show` operations to concrete result contracts before wrapping for terminal display. Preserve standalone operation and formatting. Include companion-side CT install delegation. Integrate post-link packaging with the existing PowerShell build/update flow.

| Target | Source anchors | Required evidence |
| --- | --- | --- |
| Teamy Transcriber | `src/cli/model/show/model_show_cli.rs`, `tools/install-cuda-native.ps1` | Complete CLI inventory, typed `exists` field, CUDA inventory, standalone help |
| Teamy TTS | `src/cli/model/model_cli.rs`, `src/model_registry/catalog.rs`, `tools/update-cuda-native.ps1`, `native/src/rnn.rs` | Complete CLI inventory, typed `sample_rate_hz` field, CUDA/cuDNN inventory, standalone help |
| Independent third mod | Separately built test package with a novel Thing and operation | Discoverable without recompiling CT or adding a host-specific allowlist |

**Verify** — In each companion run `cargo check --locked --offline` with the intended native prerequisites and compare its reflected CLI inventory to the packaged metadata. Confirm the shared crates use compatible Facet, Figue and cancellation releases. The initial pins differ across repositories. Record the resolved sources, features and versions.

### [x] 3.2 Protect shared native dependencies

**Evidence** — Isolated PowerShell checks against TTS tools/runtime-inventory.ps1 passed for conflict refusal before any copy, missing-file copy and reuse of identical existing bytes without timestamp changes. TTS still supports GLADOS_CUDNN_LIBRARY in standalone mode. The local provider launcher clears the parent environment and uses only the executable directory on PATH. The inventory authenticates the declared adjacent DLLs only.

Both installers can target Cargo's shared bin directory. Change TTS to avoid replacing another application's differing runtime DLLs. Include the executable and explicitly enumerated local runtime dependencies with hashes. Account for dynamic loading and path overrides. Document coverage limits. Keep user configuration, recordings and mutable data separate. Do not hash the entire shared directory.

**Verify** — Stage isolated test installs with an identical DLL and a conflicting DLL. Demonstrate reuse or safe refusal, no unrelated changes, and detection of a changed DLL with an unchanged executable. Avoid modifying the user's installed applications.

**Packaging evidence** — Staged TTS help and static inventory succeeded with 14 groups, 24 DLLs and sample_rate_hz as core::u32. The independently linked rain_gauge example advertises a nested station, renamed field and unknown reset output. Packaged all three using tools/package-ctmp.ps1. The launch sentinel for rain-gauge remained absent after registration, activation and shell discovery.

### [x] 4.1 Persist registration, discovery and version decisions

**Evidence** — Ran `cargo test --offline --locked -p cloud_terrastodon_mods --test lifecycle` twice, three tests passed. Managed source updates, in-place replacement and restoration, dependency changes and revocation covered. The native smoke test used CLOUD_TERRASTODON_PROFILE and CTMP_HOME under a dedicated QA directory with staged copies only.

Default to managed copies with a per-build directory and a record of the original source. Support explicit in-place tracking. Inspect registered sources and discover updates via PATH without executing candidates. Track known versions, observed locations, inventory checks, version permits, explicit revocations and selection separately. List CT's current built-ins in Mods even before permission.

**Verify** — Exercise the upgrade example across restarts for both modes, including same-label rebuilds, missing dependencies and a managed source update. Prove exact restoration resumes A, then repeat separately after disablement, revocation, selection of B and a conflicting activation. Confirm no discovery or update action grants permission.

### [x] 4.2 Make catalogue changes atomic

**Evidence** — The lifecycle tests exercise competing writers, conflict rollback, multiple IDs and explicit replacement. Native mod permit --activate succeeded in one request for 11 built-ins and three independent executables. Runtime integration confirmed that a prepared request cannot execute after deactivation.

Use one workflow for CLI and GUI mutations. Revalidate the complete proposed activation set including aliases, version identity and file presence. Handle concurrent writers and stale observations without losing an update. Preserve the previous usable catalogue on failure. Refresh open consumers at a command boundary and keep one consistent snapshot per pipeline.

**Verify** — Test both conflict examples, an explicit replacement, two permitted builds of one ID, multiple IDs from one binary, simultaneous changes and interrupted persistence. Reopen storage after a rejected bulk change and compare all grants and selections.

### [x] 5.1 Ship shared mod management and the egui Mods page

**Evidence** — Native mod list returned only unpermitted built-ins at cold start. Native mod add accepted the three managed builds. The egui manager uses ReflectedTable, with selection keyed by mod and digest, background inspection, explicit replacement and a notebook error link. Headless egui tests `mods_page_uses_version_keys_for_sorted_shift_ranges` and `mods_page_rejects_conflicts_and_replaces_atomically` passed. The latter clicked through bulk permit and activate, a rejected collision, separate permit, explicit replacement and revoke, checking the isolated catalogue after each decision.

Provide list, inspect, add, remove, permit, revoke, activate and deactivate workflows, plus combined permit-and-activate. Show identity, version, origin, presence, changed files, permit, selection and conflict details. Use [ReflectedTable](../crates/ui_egui/src/reflected_table.rs) for Ctrl toggles and Shift ranges. Keep the management page and CLI reachable with zero active mods. Follow [CLI and egui parity](cli-egui-parity.md).

**Verify** — Run `cargo run --locked --offline --bin cloud_terrastodon -- mod list` against an isolated profile once implemented. Cross-check CLI and GUI after each change. Exercise first launch, bulk selection after sorting, rejected activation, replacement and revocation on the real page. Verify an updated CT needs fresh built-in permits.

### [x] 5.2 Exercise management through notebooks and Agent Chat

**Evidence** — The notebook binds CTMP approvals to canonical arguments. Preparation leaves limited grants for dispatch. Agent Chat defers log use to executor admission for these calls. `cargo test --offline --locked -p cloud_terrastodon_entrypoint --test mod_admission` passed `exact_management_grants` for both origins. Neither absence nor a different target changed state. Each one-use permit was consumed only at dispatch and could not be replayed. A remembered exact grant permitted two new activations after separate revocations. An explicit denial then blocked the same request for each principal.

Expose the same typed mutations once the relevant mod is active. Preserve the caller's identity and use the existing approval system. Review the exact target build and changes, including the full set for bulk actions. A proposed policy change cannot authorize itself.

**Verify** — With isolated policy state, exercise both callers. Missing permission and explicit denial leave state unchanged. Approve one specific request, confirm the requested change persists, then verify a second request needs fresh approval in the absence of a standing rule. Check deliberate remembered rules separately. Confirm a stale target or conflicting bulk action cannot partially apply.

### [x] 6.1 Show live structured help

**Evidence** — With CT build 055c7ee9 a cold shell help list reported the disabled shell owner. After activation, shell help list --short included both model show operations, rain-gauge recent/reset, mod list and echo. The same CT binary handled all three providers without a new link. Seven `help_` shell tests passed. `live_notebook` kept one workspace open across a second process deactivating and reactivating rain-gauge. Both help and agent discovery reflected the change on their next query.

Unify [structured help](../crates/shell/src/shell_help_command.rs), [text and short forms](../crates/shell/src/help_command.rs), suffix resolution, the notebook command panel and agent discovery around active versions. Keep per-context filtering. Gate shell help, including suffixes, on the shell mod. Resolve active spellings first. Use inactive metadata only for diagnostics when no active route matches. Distinguish disabled owners, missing files and unknown commands. Offer the notebook jump to Mods. Render help without probing, spawning or connecting. Preserve active built-ins when a manifest is invalid.

**Verify** — Run `cargo test --locked --offline -p cloud_terrastodon_shell --lib help_`. On first launch check the error and its destination. In the same notebook exercise `help list`, `help list --short`, `help tts`, `transcriber model show --help` and piped help. Register another build with a distinctive command and different docs. Verify neither appears until activation in a second process, then confirm the next query switches to that build alone. Test aliases, unknown paths, agent discovery, deactivation and the positional separator.

**Optional follow-up from Q35** — Consider `teamy-tts --version` in the shell, reporting the active build first and optionally listing other permitted inactive builds from local metadata. Keep this separate from ordinary help.

### [x] 6.2 Validate foreign pipelines offline

**Evidence** — Ran all four cells below through the native shell using the same managed installations across a CT rebuild. The new CT build required new built-in permits. Received bool and u32 and both invalid projections failed at stage 2. Also verified rain recent with select station then select code (Vec<String>), select millimetres (Vec<u32>), rejection of the sensitive secret field and rejection of rain reset with unavailable output. Suffix help for Transcriber and help tts piped to select name both succeeded. Rain launch marker absent throughout. No interactive app or model required. `live_notebook` passed the same checks through notebook preparation with a single workspace and no launch marker. The shell regression `refuses_to_run_the_prefix_when_shape_cannot_be_planned_from_the_types` passed.

Extend [ShellPipelineShape](../crates/shell/src/shell_pipeline_shape.rs) beyond static shapes. Plan against owned descriptors, preserving domain identity, effective field names, field visibility and collection semantics. Inspecting a pipeline must never execute its prefix. Runtime-only key lookup cannot prove static validity.

**Verify** — Run `cargo test --locked --offline -p cloud_terrastodon_shell --lib refuses_to_run_the_prefix_when_shape_cannot_be_planned_from_the_types`. With relevant mods permitted and active, providers stopped and no prior results, demonstrate these cells.

| Notebook expression | Expected before any invocation |
| --- | --- |
| `transcriber model show \| select exists \| shape` | Boolean |
| `tts model show glados \| select sample_rate_hz \| shape` | Unsigned 32-bit integer |
| `transcriber model show \| select sample_rate_hz` | Reject missing field |
| `tts model show glados \| select exists` | Reject missing field |

Also check a nested third-party type, a renamed field, sensitive/omitted fields, and an explicitly unknown result. Record zero provider launches, connections and operation data reads for inspection. Close milestone one only when all six batches have evidence, including the real notebook and cold-start/restart checks.

## Navigation and runtime

### [x] 7 Explore pages built from typed expressions · Q30, Q37

**Evidence** — `operation_page_address_round_trip` passed in the egui suite. Page arguments and table presentation survive navigation history. The fixture embeds a read-only destination in the registration. In `live_notebook`, the source and resource-group route resolved without a service request. A second process deactivated the provider. The destination disappeared and the saved address stopped resolving. Reactivation restored both. The omnibox search regression passed. The operation page runs only after an explicit click. It uses a generic reflected grid for this first route. Existing dedicated pages remain in place.

The current [navigation list](../crates/ui_egui/src/portal_navigation.rs) and [page targets](../crates/ui_egui/src/portal_page.rs) are compiled. The [address bar](../crates/ui_egui/src/portal_address.rs) can render CLI addresses. [Omnibox](../crates/ui_egui/src/portal_omnibox.rs) input currently drives search. Resource group filters and table sort live outside the generated command.

Let mods contribute stable navigation IDs, labels, icons and routes. Start with a generic host-rendered page. Explore a restricted UI expression context composing CT widgets such as Facet tables and account pickers. Consider an inspector that shows each widget's expression. For Transcriber, consider bounded waveform data, recent text and listening state. No decision to transport draw calls or require Weavy. A broad UI migration needs its own scope.

**Agreed address model** — Keep account, tenant and service-side filters on the underlying operation. Put local search, sorting, grouping and filtering on a reusable `table` stage piped from that operation. Changes to pickers and table controls update the address. Express a request to reveal a particular element by stable identity. Leave pixel offsets, focus and hover local. Exact syntax and paste interaction remain design work. Preserve normal permission checks.

**Verify** — Round-trip a resource-group page filtered to Canada Central and sorted by name descending, change account, navigate back and inspect the restored query and presentation. Resize the window or reorder rows and confirm the same requested item is revealed. Verify one contributed destination and behavior when its mod is deactivated.

### [x] 8 Prove one authorized end-to-end Vox call

**Evidence** — Local paths to Vox and Vox Stream at `db3d7b4e` resolved offline. The new CTMP Vox crate and the independently linked `status_provider` example compiled. The isolated `authorized_vox` test exercised Windows child-process pipes, a typed Vox service, an exact CTMP registration exchange and a one-use grant. Missing policy, abstention, explicit denial, stale snapshot, expiry, wrong origin and wrong arguments all left the startup marker absent. Reuse returned the same PID and incremented its call count. A denied reuse consumed no call. The local projection returned true. Deactivation invalidated a prepared cell. A registration mismatch withheld the new argument. Cancellation during a slow request dropped the session and the next call started a fresh provider. This proves one typed status codec. Other exported commands remain available for offline inspection. No TTS or transcription service was launched.

Use a typed read-only status operation and local transport. Require an affirmative, current permit before dialing, including when general policies are missing or abstain. Bind provider, version, principal, canonical arguments, operation and contract. Verify the connected provider against registered metadata and negotiate compatibility before sending user data. Recheck permits on reused connections. Keep result disclosure separate.

**Verify** — Prove zero connects for missing, denied, expired and stale permits at the transport boundary. Exercise a real local provider for a typed response, reuse, cancellation and mismatch handling. Start with whole typed results and local projections. Consider provider-side pipeline execution only after measuring it.

**Dependency lead** — Super Factory Manager's CLI pins [TeamDman/vox at db3d7b4e](https://github.com/TeamDman/vox/commit/db3d7b4e4f76658eda22221a72d9fbf22fa9cce5), matching CT's Facet rc.11 and Figue rc.10 at review. The published Vox rc.9 used by MFT pins older Facet despite the identical package version. Verify resolution and local transport before relying on it. Inspect Vox's `rust/vox-codegen/src/schema_compat.rs` and `rust/vox-phon/src/schema.rs` for owned snapshots and schema bundles. Phon already uses Weavy internally.

**Beyond these batches** — Authentication providers should become first-class contributions, including future services such as CurseForge. Design external credential handling separately. The later Ollama Agent Loop uses a voice preset, finalized transcript input, a specific spoken acknowledgement targeting about ten seconds and separate deeper work. Report queuing only after confirmation. Stop playback locally, cancel queued audio, prevent echo and replay on reconnect, and report reply/playback identity, reason and actual playback position. Preserve uncertainty about the last definitely played word or segment. Prefer alignment from the provider, with rendered-audio transcription as fallback. Keep these goals independent of offline discovery.
