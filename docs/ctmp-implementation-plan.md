# Cloud Terrastodon Mod Protocol implementation plan

**Status** — Alignment in progress through Grill Me Q32, 2026-12-13. Planning only.
**Branch** — `feature/ctmp`, based on `revamp/shell-operation-authorization` at `79292170` (includes teamy-cancellation 0.8.5).
**Resume here** — Finish alignment with the user and record the answers under the affected items. Wait for confirmation of shared understanding before coding. Then start with 1.1. No implementation batches or runtime checks have been completed.

## What the first milestone proves

With Teamy Transcriber and Teamy TTS stopped, register both packaged executables while the CT application is closed. Open an existing notebook and see their commands in ordinary help, including permission state. Change registration from another terminal. The next query in that same notebook sees the change. Validate a pipeline over a result type CT has never compiled, without running its producer. Repeat with an independently authored third mod and an unchanged CT binary.

**Stop after batches 1–6.** The Mods management page belongs here. General UI composition and routing (7), the first authorized Vox round trip (8), and voice automation come later. Do not wait for an LLM, a device, a running provider, frontier sign-in or a Weavy design to prove offline discovery.

### Maintaining this plan

Use [ ] for pending, [~] for started, [x] for verified and [!] for blocked. Update each heading and put completion evidence directly below it. Include affected repositories, revisions, exact checks and results, unresolved risks and the next safe step. On a block, record the failing evidence and unblock condition. Update decisions in place when superseded. Keep this file with the work through context resets.

Read [AGENTS.md](../AGENTS.md) and each companion's instructions before editing. Inspect Git status and preserve other work. Transcriber had unrelated local edits at review. Keep coherent review batches across repositories and record the corresponding revisions here. Use the existing target directory. Stop for the user on disk exhaustion. Inspect tests before running them. Cargo offline mode controls dependency fetching only. Use isolated local configuration and synthetic data, without production accounts, transcripts or recordings.

## Agreed behavior

### One registry, several consumers · Q1–9, Q13–16, Q26

- One process may provide several independently selectable mods. Give CT's own shell, Azure, Azure DevOps, Ollama and other families logical mod IDs from the outset. Retain Linkme for compiled registrations. CT owns the combined catalogue. A runtime descriptor carries data, never a fabricated static Facet shape, executable adapter or permission.
- Register the whole CLI surface by default, including interactive commands. An operation may reject an unsupported context. Keep discovery, context eligibility, version permission, operation approval and disclosure of results distinct. Preserve the isolated rule-evaluation context. No OS shell escape, arbitrary executable path or generic RPC tool for agents.
- Native CT dispatch and the composed shell consume the same definitions. Direct `ct mod list` always reaches CT management. Direct `ct az subscription list` retains its existing native policies. Inside `ct shell "az subscription list"`, notebooks and agent calls, each stage needs its contributing mod active. `select` needs the shell mod. Agent calls additionally need the applicable operation permissions. A nested command cannot turn a shell request into trusted native dispatch.
- Use ordinary advertised command trees. Examples are `teamy-tts` with alias `tts`, `teamy-transcriber` with alias `transcriber`, and `azure` with alias `az`. No mandatory mod prefix or double-colon command grammar. Resolve aliases to the same canonical operation and grant. Preserve the optional shell `ct` prefix as parser syntax. Unify the two existing `echo` definitions around a registered CLI operation, preserving meaningful pipeline input/output.
- Registration and help work headlessly. The companion's install subcommand delegates to CT's registration logic. CT also accepts an executable directly. Neither path requires the target GUI or daemon to be running. Reading metadata never launches a candidate. Managed file locations stay host-side.

### Types and contracts · Q2, Q10–14, Q23–24

- CTMP lives in a lightweight, independently consumable crate in this workspace. Keep Azure, egui and CT application startup out of it. Use Figue for general CLI reflection, Facet for owned versioned metadata, Vox and Phon for transport and wire schemas. CT owns policy, composition and execution. Reuse existing reflection before adding upstream Figue work.
- A Thing has an owning mod ID and a unique exported name, e.g. `teamy-transcriber::TranscriptId`. Rust source paths and module moves do not alter that identity. No mandatory V1 suffix. A breaking semantic change with unchanged representation needs a new name such as `TranscriptIdV2`. References to another mod's Things retain that owner's ID. Check structural compatibility separately. Two newtypes wrapping the same scalar remain distinct.
- Export nested records, identifiers, enums, collections and intermediate results reachable from operations. Preserve field names as the shell sees them, skipped/sensitive field rules and explicit domain identity. A Phon schema alone can collapse transparent wrappers. Keep operation inputs, outputs, effects, argument constraints, context requirements and CLI spellings linked to the same registration.
- Give no result, known structured output and unavailable output metadata distinct representations. Allow migration of custom or streaming outputs. Unknown metadata cannot establish successful static validation. The complete CLI stays discoverable during migration.

### Version lifecycle · Q17–22, Q25–29

| Fact | Invariant |
| --- | --- |
| Known | CT remembers a version's embedded contract and build identity independently of its presence and permission. |
| Present | A location contains the matching executable and declared dependency inventory. Missing, changed or unverifiable files cannot satisfy this check. |
| Permitted | A revocable decision covers this exact mod version and build. Multiple versions may be permitted. New builds, including built-ins after a CT update, start unpermitted. |
| Selected | A map keyed by mod ID holds zero or one selected version per ID. Disablement clears selection independently of revocation. |
| Active | Only a matching present, permitted selection in a valid catalogue contributes executable routes. Provider liveness is a separate observation. |
| Invocation | Check principal, context, provider, mod version, canonical operation, contract, arguments and effects at the call boundary. A version permit alone grants no operation. |

**Upgrade example.** Permit and select A. If an in-place update replaces it with B, retain the record and permit for absent A. Discover B as present and pending even when its release label is unchanged. Never silently substitute B. Restoring identical A restores eligibility unless its permit was explicitly revoked. Upgrading and revoking A are distinct actions. A managed A remains usable when its original source updates to B.

**Conflict example.** An active shell provides `select`. Another permitted mod claims that command or alias. Validate the complete proposed selection before publishing. Reject a conflicting activation, identify both owners and retain the working catalogue. A ten-row change with one conflict changes nothing, including grants in a combined permit-and-activate action. Support an explicit atomic replacement that deselects one and selects the other. This supersedes global lockout, automatic disabling and unconditional built-in precedence. Inactive advertisements cannot reserve names.

**Fresh launch.** No mods start enabled or permitted. The native management CLI and egui Mods page stay reachable. Known unpermitted commands appear in ordinary structured help with visible status and ownership. Agents can discover them without acquiring execution rights. This supersedes human-only discovery and hiding unpermitted commands.

## Milestone one · Q32

Checks below are planned, run from this repository unless marked otherwise. Existing tests are regression anchors. Add focused checks for the new behavior and record their actual names and outcomes here. Examples using `ct` denote the native Cloud Terrastodon CLI. The Cargo binary is `cloud_terrastodon`. Proposed mod commands are acceptance examples.

### [ ] 1.1 Extract reusable execution contracts

Trace [Operation](../crates/execution/src/operation.rs), [CliCommand](../crates/app/src/cli_command.rs), [AuthenticationProvider](../crates/execution/src/authentication_provider.rs) and [execution dependencies](../crates/execution/Cargo.toml). The blanket CLI implementation already derives output from `Operation::Output`. Keep it. Separate generic operation registration from concrete service selectors, session handling and canonicalization in execution and auth_types. Keep cancellation, principal and account isolation, cache partitioning, action spaces and authorization intact. Provide registration points for service adapters. No credential bytes in exported metadata.

**Verify** — Check the shared crate dependency graph with `cargo tree --locked -p cloud_terrastodon_registry` and repeat for the extracted crates. Build an independent consumer without cloud service types, UI or the application. Run `cargo test --locked --offline -p cloud_terrastodon_entrypoint --lib all_registered_operations_expand_valid_acyclic_action_spaces`. Verify scoped auth and cancellation with existing offline tests.

### [ ] 1.2 Unify the command catalogue

Start at [native composition](../crates/entrypoint/src/cli/mod.rs), [shell CLI source](../crates/shell/src/shell_cli_source.rs) and [agent catalogue](../crates/shell/src/agent_shell_command.rs). Reconcile native-only and shell-only leaves, including `echo`. Attach ownership once. Preserve context-specific availability and interactive restrictions. Distinguish advertised commands from callable commands in existing catalogue tests.

**Verify** — Run `cargo test --locked --offline -p cloud_terrastodon_entrypoint --lib all_contract_registrations_resolve_a_registered_thing` and `cargo test --locked --offline -p cloud_terrastodon_shell --lib parses_bare_and_ct_prefixed_commands`. Exercise native vs shell permissions, aliases, pipeline echo and the empty selection case. Prove no duplicate operation registration.

### [ ] 2.1 Export CTMP metadata from the linked registry

Build a versioned manifest for one provider with one or more mods. Include protocol compatibility, identities, types, operations, command metadata and dependency inventory. Reuse [nested shape traversal](../crates/registry/src/registered_shape.rs) and [operation contracts](../crates/registry/src/registered_operation.rs). Keep runtime constructors and machine-local state in their owner process.

**Verify** — Round-trip a typed multi-mod fixture. Test independent modules with the same short type name, transparent IDs, deliberate cross-mod references, missing references, incompatible contracts and reordered declarations. Verify moving a source file preserves an exported identity.

### [ ] 2.2 Package and inspect executables

After linking, run the trusted build artifact's registry exporter in the packaging workflow. Embed the result as a Windows resource before signing. Compute the final executable digest externally after embedding and any signing. Avoid a self-referential digest. Use the actual linked registrations. A normal build script runs too early to inspect them. Keep install-time inspection static and validate version and bounds before accepting metadata.

**Verify** — Compare exported and independently extracted metadata. Inspect a test executable that records any launch and prove zero launches. Reject missing, malformed, unsupported and inconsistent metadata without disturbing other registrations. Demonstrate one provider exposing two mods independently.

### [ ] 3.1 Migrate Teamy Transcriber and Teamy TTS

In each companion, adapt `src/cli/mod.rs` and its leaves to CT's shared registrations. Export all commands. Migrate both `model show` operations to concrete result contracts before wrapping for terminal display. Preserve standalone operation and formatting. Include companion-side CT install delegation. Integrate post-link packaging with the existing PowerShell build/update flow.

| Target | Source anchors | Required evidence |
| --- | --- | --- |
| Teamy Transcriber | `src/cli/model/show/model_show_cli.rs`, `tools/install-cuda-native.ps1` | Complete CLI inventory, typed `exists` field, CUDA inventory, standalone help |
| Teamy TTS | `src/cli/model/model_cli.rs`, `src/model_registry/catalog.rs`, `tools/update-cuda-native.ps1`, `native/src/rnn.rs` | Complete CLI inventory, typed `sample_rate_hz` field, CUDA/cuDNN inventory, standalone help |
| Independent third mod | Separately built test package with a novel Thing and operation | Discoverable without recompiling CT or adding a host-specific allowlist |

**Verify** — In each companion run `cargo check --locked --offline` with the intended native prerequisites and compare its reflected CLI inventory to the packaged metadata. Confirm the shared crates use compatible Facet, Figue and cancellation releases. The initial pins differ across repositories. Record the resolved sources, features and versions.

### [ ] 3.2 Protect shared native dependencies

Both installers can target Cargo's shared bin directory. Change TTS to avoid replacing another application's differing runtime DLLs. Include the executable and explicitly enumerated local runtime dependencies with hashes. Account for dynamic loading and path overrides. Document coverage limits. Keep user configuration, recordings and mutable data separate. Do not hash the entire shared directory.

**Verify** — Stage isolated test installs with an identical DLL and a conflicting DLL. Demonstrate reuse or safe refusal, no unrelated changes, and detection of a changed DLL with an unchanged executable. Avoid modifying the user's installed applications.

### [ ] 4.1 Persist registration, discovery and version decisions

Default to managed copies with a per-build directory and a record of the original source. Support explicit in-place tracking. Inspect registered sources and discover updates via PATH without executing candidates. Track known versions, observed locations, inventory checks, version permits, explicit revocations and selection separately. Keep CT's own current built-ins discoverable even before permission.

**Verify** — Exercise the upgrade example across restarts for both modes, including same-label rebuilds, missing dependencies, restoration after revocation, and a managed source update. Confirm no discovery or update action grants permission.

### [ ] 4.2 Make catalogue changes atomic

Use one workflow for CLI and GUI mutations. Revalidate the complete proposed activation set including aliases, version identity and file presence. Handle concurrent writers and stale observations without losing an update. Preserve the previous usable catalogue on failure. Refresh open consumers at a command boundary and keep one consistent snapshot per pipeline.

**Verify** — Test both conflict examples, an explicit replacement, two permitted builds of one ID, multiple IDs from one binary, simultaneous changes and interrupted persistence. Reopen storage after a rejected bulk change and compare all grants and selections.

### [ ] 5.1 Ship the native management CLI and egui Mods page

Provide list, inspect, add, remove, permit, revoke, activate and deactivate workflows, plus combined permit-and-activate. Show identity, version, origin, presence, changed files, permit, selection and conflict details. Use [ReflectedTable](../crates/ui_egui/src/reflected_table.rs) for Ctrl toggles and Shift ranges. Keep the management page and CLI reachable with zero active mods. Follow [CLI and egui parity](cli-egui-parity.md).

**Verify** — Run `cargo run --locked --offline --bin cloud_terrastodon -- mod list` against an isolated profile once implemented. Cross-check CLI and GUI after each change. Exercise first launch, bulk selection after sorting, rejected activation, replacement and revocation on the real page. Verify an updated CT needs fresh built-in permits.

### [ ] 6.1 Show live structured help

Unify [structured help](../crates/shell/src/shell_help_command.rs), [text and short forms](../crates/shell/src/help_command.rs), suffix resolution, the notebook command panel and agent discovery. Keep per-context filtering. Display known unpermitted commands with explicit metadata. A visible entry cannot make a provider callable. Handle offline providers without probing, spawning or connecting. Preserve built-ins when a manifest is invalid.

**Verify** — Run `cargo test --locked --offline -p cloud_terrastodon_shell --lib help_`. In the same open notebook exercise `help list`, `help tts`, `transcriber model show --help` and piped help before and after a second process changes registration. Inspect actual structured results and rendered labels. Test active and unpermitted versions, aliases, unknown paths, agent discovery and the positional separator.

### [ ] 6.2 Validate foreign pipelines offline

Extend [ShellPipelineShape](../crates/shell/src/shell_pipeline_shape.rs) beyond static shapes. Plan against owned descriptors, preserving domain identity, effective field names, field visibility and collection semantics. Inspecting a pipeline must never execute its prefix. Runtime-only key lookup cannot prove static validity.

**Verify** — Run `cargo test --locked --offline -p cloud_terrastodon_shell --lib refuses_to_run_the_prefix_when_shape_cannot_be_planned_from_the_types`. With relevant mods permitted and active, providers stopped and no prior results, demonstrate these cells.

| Notebook expression | Expected before any invocation |
| --- | --- |
| `transcriber model show \| select exists \| shape` | Boolean |
| `tts model show glados \| select sample_rate_hz \| shape` | Unsigned 32-bit integer |
| `transcriber model show \| select sample_rate_hz` | Reject missing field |
| `tts model show glados \| select exists` | Reject missing field |

Also check a nested third-party type, a renamed field, sensitive/omitted fields, and an explicitly unknown result. Record zero provider launches, connections and operation data reads for inspection. Close milestone one only when all six batches have evidence, including the real notebook and cold-start/restart checks.

## Later work and unresolved decisions

### [ ] 7 Explore pages built from typed expressions · Q30

The current [navigation list](../crates/ui_egui/src/portal_navigation.rs) and [page targets](../crates/ui_egui/src/portal_page.rs) are compiled. The [address bar](../crates/ui_egui/src/portal_address.rs) can render CLI addresses. [Omnibox](../crates/ui_egui/src/portal_omnibox.rs) input currently drives search. Resource group filters and table sort live outside the generated command.

Let mods contribute stable navigation IDs, labels, icons and routes. Start with a generic host-rendered page. Explore a restricted UI expression context composing CT widgets such as Facet tables and account pickers. Consider an inspector that shows each widget's expression. For Transcriber, consider bounded waveform data, recent text and listening state. No decision to transport draw calls or require Weavy. A broad UI migration needs its own scope.

**Open** — What must survive copying a page address? Proposal for review: keep account, tenant and service-side filters on the underlying operation. Encode local search and sorting in a reusable table presentation stage, using stable field names. Keep focus and scroll local. Changing a picker updates the address. Pasting should parse and preview a destination before navigation. Preserve plain resource search and normal permission checks.

**Verify** — Round-trip a resource-group page filtered to Canada Central and sorted by name descending, change account, navigate back and inspect the restored query and presentation. Verify one contributed destination and behavior when its mod is deactivated.

### [ ] 8 Prove one authorized end-to-end Vox call

Use a typed read-only status operation and local transport. Require an affirmative, current permit before dialing, including when general policies are missing or abstain. Bind provider, version, principal, canonical arguments, operation and contract. Verify the connected provider against registered metadata and negotiate compatibility before sending user data. Recheck permits on reused connections. Keep result disclosure separate.

**Verify** — Prove zero connects for missing, denied, expired and stale permits at the transport boundary. Exercise a real local provider for a typed response, reuse, cancellation and mismatch handling. Start with whole typed results and local projections. Consider provider-side pipeline execution only after measuring it.

**Dependency lead** — Super Factory Manager's CLI pins [TeamDman/vox at db3d7b4e](https://github.com/TeamDman/vox/commit/db3d7b4e4f76658eda22221a72d9fbf22fa9cce5), matching CT's Facet rc.11 and Figue rc.10 at review. The published Vox rc.9 used by MFT pins older Facet despite the identical package version. Verify resolution and local transport before relying on it. Inspect Vox's `rust/vox-codegen/src/schema_compat.rs` and `rust/vox-phon/src/schema.rs` for owned snapshots and schema bundles. Phon already uses Weavy internally.

**Beyond these batches** — Authentication providers should become first-class contributions, including future services such as CurseForge. Design external credential handling separately. The later Ollama Agent Loop uses a voice preset, finalized transcript input, a specific spoken acknowledgement targeting about ten seconds and separate deeper work. Report queuing only after confirmation. Stop playback locally, cancel queued audio, prevent echo and replay on reconnect, and report reply/playback identity, reason and actual playback position. Preserve uncertainty about the last definitely played word or segment. Prefer alignment from the provider, with rendered-audio transcription as fallback. Keep these goals independent of offline discovery.

## Round 6 proposals awaiting user decisions

These are recommendations. Replace each with the agreed behavior before treating it as a requirement.

- **Q33 · First run.** Let the host inspect the catalogue through plain help, targeted help and help suffixes even with no mods active. Ordinary pipeline stages such as `select` still require activation. Alternatively require the shell mod for all shell help and use native management for initial inspection.
- **Q34 · Permission changes.** Keep grant, revoke, activation and replacement actions in the native management CLI and the host's Mods page. Allow inspection from notebooks and agents. Prevent a composed expression from changing its own authority.
- **Q35 · Multiple builds in help.** Group by command path and owner. Identify the active build and flag present unpermitted alternatives, including new commands. Keep absent history in mod inspection. Keep short help as unique paths and label eligibility in detailed help. Do not insert unreviewed provider prose into the agent's automatic tool description.
- **Q36 · Restoration.** If selected in-place A disappears, remember the selection but suspend execution. Resume only if the identical permitted A returns, there is no replacement selection or explicit disablement, and the proposed catalogue still validates. Never select a different build automatically.
- **Q37 · Later UI.** Decide whether a pasted page address restores the precise view or only the underlying query. See batch 7. This decision can wait until after milestone one.

Confirm the milestone-one plan with the user before implementation.
