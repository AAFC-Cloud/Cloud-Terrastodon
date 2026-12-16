# Reflected UI Control, Expression-Driven Left Nav, and Omnibar Unification Specification (Phase 2.3)

**Status:** Locked design spec (grilled + multi-model preflight audited on 2026-12-16)  
**Working branch:** `feature/ctmp`  
**Parent roadmap:** [feature-ctmp-stabilization-and-redesign.md](feature-ctmp-stabilization-and-redesign.md)  
**Depends on:** [authorization-engine-v2-spec.md](authorization-engine-v2-spec.md) (`CallerPrincipal`, `ExpressionSurface`, `DisclosurePolicy`, `ShellRuleExpression` v2) and [voice-companion-ctmp-spec.md](voice-companion-ctmp-spec.md) (generic `CtmpCall` v3 lands *before* expanded mod reflected UI)

---

## 1. Purpose and locked design decisions

Phase 2.3 unifies Cloud Terrastodon's browser chrome, Omnibar, left navigation, mod-contributed pages, and live per-tab interaction state around Facet-reflected values and CT shell expressions, fixing every crate-boundary, naming, disclosure, and discovery hazard caught in preflight:

1. **Omnibar = idempotent read-only page expression (HTTP GET) with embedded mutation cells (HTTP POST):**
   - Evolve `OperationAddress` (handling persisted `PortalTabTarget` migration and `Display` / round-trip cleanly alongside `TablePresentation` without duplicating table filter/sort state) to accept any registered read-only CT shell pipeline (built-in or mod).
   - Reject top-level expressions with `Write` or stateful-streaming side effects (`ollama run`, `tts speak`, `transcriber listen`, mutating Azure/DevOps calls) in the Omnibar; those belong inside embedded `ActionCell` / `NotebookCell` widgets.
   - Provide an expandable multi-line Studio/Power-Query expression editor shared between the Omnibar and notebook cells.
   - **Restored tab display contract:** Opening or restoring a tab from history performs **zero** provider/remote calls; the tab displays either its cached in-memory/local snapshot (with timestamp) or an explicit idle state with a `Refresh` button.
   - Clicking an embedded `ActionCell` (e.g. `"Create resource group"`) accordion-expands a pre-filled, Figue/Facet-parameterized notebook cell (or multi-step preflight workflow such as checking Azure Policy before creating), executing through one Authorization Engine v2 cycle under the true authenticated `CallerPrincipal` (removing `OperationPage::execute`'s synthetic human permit).
2. **Chrome-vs-Content expression hierarchy + bounded Ratatui-style `UiNode::Split`:**
   - Outer **Chrome layer** (inspectable on its own page) splits window space into Main Navigation, Tab Bar, Omnibar, Status/Activity Dock, and Split Panes.
   - Inner **Content layer** splits a tab's allocated area via bounded `UiNode::Split` constraints (enforcing max nesting depth, max node count, and deterministic `Min`/`Max`/`Length`/`Percentage`/`Fill` overconstraint resolution) and renders registry-backed `UiNode` primitives (`Split`, `Table`, `Status`, `Card`, `List`, `Text`, `Icon`, `ActionCell`) — or auto-renders plain domain `CliOutput` values (`Vec<T>` → table, struct → detail card).
   - **Zero crate cycles:** All `UiNode` and `PaneSemanticsSnapshot` types live in **`cloud_terrastodon_shell`** (NOT `cloud_terrastodon_registry`, which `cloud_terrastodon_execution` depends on).
   - Incremental migration: keep specialized workspaces (`Notebooks`, `AgentChat`, `Mods`, `Permissions`, `Home`) native-first with reflected `PortalTabUiState`, while migrating inventory pages incrementally onto read-only Omnibar expressions.
3. **Non-colliding `PortalTabUiState` (read-only snapshot) vs. `PortalTabUiPatch` (writable fields):**
   - Rename `TabUiState` to **`PortalTabUiState`** (avoiding collision with `crates/ui_ratatui/src/object_explorer/tab_ui_state.rs:14`).
   - Separate read-only telemetry (`scroll.content_width`, `scroll.content_height`, `viewport_*`, `generation`) from writable **`PortalTabUiPatch`** fields (`scroll_offset_x/y`, `search_query`, `sort_column`, `sort_ascending`, `selected_ids`, `focused_node`, `expanded_action_cells`) so invalid patches to computed layout extents are unrepresentable.
   - **Reconcile CLI namespace & RPC transport:** Fold tab inspection/control under the existing **`agent window`** (or unified top-level **`window`**) command family (`window tab list`, `window tab show <tab>`, `window tab patch <tab>`, `window tab scroll|focus|select|invoke`), carried over `WindowAction` (`crates/ctmp_vox/src/window_action.rs`) with host-authenticated `CallerPrincipal` (separate from mod-provider `CtmpCall`).
   - **No approval forgery:** Reflected UI actions route through the exact same widget handlers as mouse/keyboard input and never impersonate `CallerPrincipal::Human` or auto-submit authorization reviews.
4. **Expression-driven left navigation (`NavEntrySpec` + strictly local-cache-only startup snapshots):**
   - Unify built-in, user-pinned, and mod-contributed left-nav entries onto `NavEntrySpec`.
   - **Zero startup provider/network calls (fixing preflight contradiction):** Background `NavSnapshotWorker` startup evaluation is restricted to **pure local/cached state only** (excluding `Solicit` and remote/mod provider calls); remote badge updates require explicit user refresh or opt-in cached inventory updates, keeping `portal_navigation` strictly O(1) snapshot reads with zero render-thread disk or RPC I/O (and removing `self.mods.inventory(ui)` from the draw path).
5. **Three-tier progressive CTMP guest UI + host-owned fail-closed `PaneSemanticsSnapshot`:**
   - **Tier 1 (after generic `CtmpCall` v3):** Host-rendered mod views (`Status`, `Table`) with explicit `Refresh` and named typed actions (proving zero provider calls on discovery/open/restore/repaint and zero model leakage without explicit disclosure).
   - **Tier 2:** Bounded typed `UiNode` layout snapshots from CTMP guests (never per-frame RPC) + versioned Facet `PaneSemanticsSnapshot { generation, revision, root, focused, nodes }` + `SemanticAction { generation, revision, node_id, kind, value }`.
   - **Fail-closed disclosure projection (Astra P0 fix):** `SemanticNode.name_disclosure` defaults to **`DisclosurePolicy::Hidden`** for guest/untrusted nodes. Rather than naively blanking only `name`, the host emits a dedicated disclosure-authorized projection for agent inspection with **opaque node IDs** and redacted selection/search/bounds where backed by hidden data, while AccessKit → Windows UIA receives the full screen-reader tree for human accessibility (keeping existing egui AccessKit tests intact via subtree integration).
   - **Generation & revision retry safety:** Stale `(generation, revision)` actions fail closed with a structured error returning the current `generation` so agents can re-read state and retry safely.
   - **Tier 3 (reserved future seam, out of Phase 2.3 build scope):** Isolated guest custom canvas separating CTMP control/semantics from Windows shared D3D11/D3D12 texture or DirectComposition swap chain (with shared-memory fallback).

---

## 2. Domain types (`cloud_terrastodon_shell`, zero crate cycles)

All production types follow [AGENTS.md](../../AGENTS.md) (one type per file, Facet-only, `#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]` on wire/persisted records, `register_thing!`).

### 2.1 `UiNode` & layout constraints (`cloud_terrastodon_shell`)
- `SplitDirection`: `Horizontal | Vertical`
- `AreaConstraint`: `Fill(u16) | Percentage(u16) | Length(u32) | Min(u32) | Max(u32)` (with deterministic solver + hard bounds: max depth `16`, max nodes `512` per snapshot)
- `UiNode`: `Split { direction, constraints, children }` | `Table(TableViewNode)` | `Status(StatusViewNode)` | `Card(CardViewNode)` | `List(ListViewNode)` | `Text(TextViewNode)` | `Icon(IconRef)` | `ActionCell(ActionCellNode)`
- Explicit supporting record structs (one file each): `TableViewNode` (reusing `TablePresentation`), `StatusViewNode`, `CardViewNode`, `ListViewNode`, `TextViewNode`, `IconRef`, `ActionCellNode`.

### 2.2 `PortalTabUiState`, `PortalTabUiPatch`, and `PaneSemanticsSnapshot` (`cloud_terrastodon_shell`)
- `PortalTabUiState` (read-only reflected inspection snapshot): `tab_id`, `generation`, `revision`, `title`, `address`, `is_active`, `scroll: ScrollState`, `focused_node`, `hovered_node`, `selected_ids`, `table: TablePresentation` (reusing `TablePresentation` instead of duplicating search/sort fields!), `expanded_action_cells`, `semantics: Option<PaneSemanticsSnapshot>`.
- `PortalTabUiPatch` (strictly writable interaction patch): optional `scroll_offset_x`, `scroll_offset_y`, `scroll_fraction_y`, `table: Option<TablePresentation>`, `selected_ids`, `focused_node`, `expanded_action_cells`.
- `PaneSemanticsSnapshot` + `SemanticNode` (`name_disclosure` defaults to `DisclosurePolicy::Hidden` on guests!) + `SemanticRole` + `SemanticActionKind` + `SemanticAction { generation, revision, node_id, kind, value }`.
- `NavEntrySpec` + `NavEntrySource` (`BuiltIn | UserPinned | ModContributed { mod_key }`) + `NavEntryPresentation` (`label`, `icon`, `badge`, `visible`) + `NavEntrySnapshot`.

---

## 3. Explicit state machines

### 3.1 Generalized Omnibar & `OperationPage` lifecycle

```mermaid
stateDiagram-v2
    [*] --> Idle: Tab opened or restored from history (zero provider/remote calls; shows cached snapshot or Refresh)
    Idle --> Authoring: User expands multi-line Studio editor
    Authoring --> Idle: Edit cancelled or syntax error persisted inline

    Idle --> ValidatingAddress: Navigate / Refresh requested
    Authoring --> ValidatingAddress: Submit expression
    ValidatingAddress --> RejectedSideEffect: Top-level expression has Write or stateful-streaming effects (must use ActionCell/Notebook)
    ValidatingAddress --> Authorizing: Read-only pipeline verified -> attach surface=Omnibar + authenticated CallerPrincipal

    Authorizing --> AwaitingApproval: Authorization Engine v2 returns Ask
    Authorizing --> Denied: Authorization Engine v2 denies (zero provider calls)
    AwaitingApproval --> Denied: Reviewer submits Deny
    AwaitingApproval --> Loading: Reviewer submits Permit

    Authorizing --> Loading: Permitted
    Loading --> Rendered: Off-UI-thread execution returns bounded UiNode (or reflected fallback) + ValueProvenance
    Loading --> Failed: Execution error persisted inline with Retry
    Loading --> Cancelled: User clicks Cancel or navigates away

    Rendered --> ActionCellExpanded: Click embedded ActionCell (parameterized HTTP POST notebook cell / preflight)
    ActionCellExpanded --> Rendered: Inner cell runs under its own Authorization Engine v2 cycle
    Rendered --> ValidatingAddress: Explicit Refresh or expression edit
    Rendered --> [*]: Tab closed (generation incremented; live handles dropped)
```

### 3.2 Expression-driven left navigation snapshot lifecycle (zero startup provider calls)

```mermaid
stateDiagram-v2
    [*] --> DefaultSnapshot: Immediate static fallback (default_label + default_icon; zero render-thread I/O)
    DefaultSnapshot --> EvaluatingLocalAsync: Background NavSnapshotWorker runs local-cache-only expressions (no provider/network/Solicit)
    EvaluatingLocalAsync --> CachedSnapshot: Atomic Arc swap + request_repaint()
    EvaluatingLocalAsync --> DefaultSnapshot: Expression failed/denied -> retain default + diagnostic tooltip
    CachedSnapshot --> EvaluatingLocalAsync: Mod catalogue revision or local cache revision changed
    CachedSnapshot --> CachedSnapshot: Every egui frame reads Arc snapshot in O(1)
```

### 3.3 Tab / guest semantics & stale-action rejection lifecycle

```mermaid
stateDiagram-v2
    [*] --> ActivePane: Open tab/pane (generation = G, revision = 0)
    ActivePane --> ActivePane: Interaction -> revision += 1 -> update AccessKit subtree & host-owned agent projection
    ActivePane --> ActionRejected: Incoming SemanticAction has generation != G (returns current G for retry)
    ActivePane --> ActionDispatched: generation == G & Authorization Engine v2 permits -> route through widget handler with true CallerPrincipal
    ActionDispatched --> ActivePane: Updates PortalTabUiState (never impersonates human approval)
    ActivePane --> Disposed: Tab closed, navigated, or guest crashed/reloaded -> generation = G + 1, detach AccessKit subtree
    Disposed --> [*]
```

---

## 4. Remaining UX polish included in Track 2 UI slice

- Chats inventory (`durable_chat.rs`): search, sort, and delete/archive actions.
- Brand-new profile mod manager (`mod_manager.rs:157-192`): fix `Update built-ins` disabled-button mismatch.
- Rich revision slider: fold unchanged raw internal state transitions cleanly.
- Remove `self.mods.inventory(ui)` synchronous access from `portal_navigation.rs:111-115`.

---

## 5. Verification gates

- Discovery, tab open/restore, startup nav evaluation, and steady-state repaints perform **zero** provider connections and **zero** synchronous disk I/O (verified by headless multi-frame egui tests).
- Omnibar rejects top-level `Write` and stateful-streaming pipelines (`ollama run`, `tts speak`, `transcriber listen`); mutations run only via embedded `ActionCell`s under authenticated `CallerPrincipal`.
- Two tabs at the same address maintain independent `PortalTabUiState`; `PortalTabUiPatch` rejects read-only layout metrics; `window tab scroll --fraction 0.5` and `window tab invoke` work with stale-generation rejection and opaque agent semantics projection.
- Existing `ui_egui` AccessKit frame tests (`agent_chat_pipeline_review.rs:565-1111`) remain green.
- `./check-all.ps1` exits 0 cleanly.
