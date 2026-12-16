# Reflected UI Control, Expression-Driven Left Nav, and Omnibar Unification Specification (Phase 2.3)

**Status:** Approved design spec (grill complete 2026-12-16; ready for implementation)  
**Working branch:** `feature/ctmp`  
**Parent roadmap:** [feature-ctmp-stabilization-and-redesign.md](feature-ctmp-stabilization-and-redesign.md)  
**Depends on:** [authorization-engine-v2-spec.md](authorization-engine-v2-spec.md) (Phase 2.1 `CallerPrincipal`, `ShellRuleExpression` v2, `ValueProvenance`, and disclosure boundaries)

---

## 1. Purpose and confirmed design decisions

Phase 2.3 unifies Cloud Terrastodon's browser chrome, Omnibar, left navigation, mod-contributed pages, and live per-tab interaction state around Facet-reflected values and Cloud Terrastodon shell expressions—without breaking Track 1's zero render-thread disk/RPC I/O invariant or Phase 2.1's authorization/disclosure boundaries:

1. **Omnibar = idempotent read-only page expression (HTTP GET) with embedded mutation cells (HTTP POST):**
   - Generalize `OperationAddress` beyond the hardcoded `azure resource-group list` + single-stage `| table` restriction to accept any registered read-only CT shell expression/pipeline (built-in or mod).
   - Provide an expandable multi-line expression editor (Power Query / Studio style, shared with notebook cells) for authoring rich Omnibar expressions.
   - Navigating to, restoring, refreshing, or repainting an address never executes mutations (and never calls external mod providers without an active permit/explicit refresh).
   - Mutations belong inside rendered pages as embedded `ActionCell` / `NotebookCell` widgets: for example, clicking a `"Create resource group"` button emitted by a page accordion-expands an embedded notebook cell (or multi-step parameterized notebook workflow) pre-filled with Figue/Facet-reflected parameters (`account`, `tenant`, `subscription`, `resource group name`) and optional pre-flight steps (such as checking against Cloud Terrastodon's Azure Policy engine before submitting the mutation), running through the same Authorization Engine v2 flow as any notebook or agent command.
2. **Chrome-vs-Content expression hierarchy + Ratatui-style area splitting:**
   - Model the desktop window like a browser whose chrome is expressed in the same declarative language as page content:
     - **Chrome layer** (inspectable on its own page, not cluttering the normal Omnibar): splits the window area into Main Navigation, Tab Bar, Omnibar, Activity/Status Dock, and Split Content Panes.
     - **Content layer:** Each tab's Omnibar expression takes the tab's allocated layout rectangle, splits it via Ratatui-style layout constraints (horizontal/vertical proportions, fixed lengths, min/max), and renders registry-backed Facet `UiNode` primitives (`Split`, `Table`, `Status`, `Card`, `Text`, `Icon`, `ActionCell`, `List`, `NavItem`)—with automatic reflected fallback rendering whenever an expression returns a plain domain `CliOutput` (`Vec<T>` → reflected table, single struct → detail card).
   - Migrate incrementally: keep specialized workspaces (`Notebooks`, `AgentChat`, `Mods`, `Permissions`, `Home`) native-first with Facet-reflected `TabUiState`, while incrementally moving data/inventory pages (`ResourceGroups`, `Subscriptions`, `Entra`, `AzureDevOps`, mod views) onto pure read-only shell-expression pages.
3. **Typed Facet-reflected `TabUiState` per tab (no artificial interaction restrictions):**
   - Separate address from live state: the address describes the source expression and presentation; **the tab owns live interaction state** so two tabs at the same address scroll, filter, and select independently.
   - Expose per-tab `TabUiState` (target/address, `scroll_offset` + `content_extent`, `focused_widget`, `hovered_item`, `selection`, `filters`/`sort`, open action cells/panels—explicitly excluding GPU/render caches) through generic CLI/shell commands (`ui tab list`, `ui tab state show <tab>`, `ui tab state patch <tab>`, plus ergonomic helpers like `ui tab scroll <tab> --fraction 0.5`), governed by Authorization Engine v2.
   - **Hard approval boundary:** No reflected click, state patch, or desktop UIA action can ever mint or impersonate a human authorization approval.
4. **Expression-driven left navigation (built-in, user-pinned, and mod-contributed):**
   - Replace hardcoded `NAVIGATION_PAGES` + static-only mod entries with unified `NavEntrySpec` definitions whose `icon`, `label`, `badge`, `visibility`, and `target` expression evaluate asynchronously off the UI thread into an O(1) cached `NavEntrySnapshot` read by egui each frame (zero render-thread I/O or RPC).
5. **Additive `ExpressionSurface` on `OperationAuthorizationScopeContext`:**
   - Add `#[facet(default)] pub surface: Option<ExpressionSurface>` (`Omnibar`, `NotebookCell`, `AgentChat`, `Chrome`, `NavEntry`, `TerminalCli`) to `OperationAuthorizationScopeContext` (exposed as `$request.surface` / `$request.scope_context.surface`), keeping `CallerPrincipal` strictly about *who* authored the request while letting v2 rules inspect *where* it runs.
6. **Three-tier progressive CTMP guest UI & Facet accessibility semantics contract:**
   - **Tier 1 (Phase 2.3 first slice):** Host-rendered views from registered `UiNode` primitives (mod contributes manifest destination, typed read source, presentation such as `Status` or `Table`, and named typed actions). Host owns egui, tab state, focus, approvals, and disclosure.
   - **Tier 2 (Phase 2.3 typed layout snapshots + Facet semantics):** Mods may emit bounded `UiNode` layout trees (`Split`, `List`, `Text`, `Status`, `ActionCell`) as snapshots over CTMP (never per-frame RPC) plus a versioned Facet semantics snapshot (`PaneSemanticsSnapshot { generation, revision, root, focused, nodes }` + `SemanticAction { generation, node_id, kind, value }`). One semantics source feeds both **AccessKit → Windows UIA** (for Narrator/NVDA) and a **disclosure-filtered agent view** (so an agent can inspect scroll/selection without seeing private captions/labels); closing or reloading a pane increments `generation` so stale actions fail closed.
   - **Tier 3 (Reserved future seam for true custom canvases — explicitly out of Phase 2.3 build scope):** Isolated guest pane separating the **control plane** (CTMP negotiation, scoped input, `PaneSemanticsSnapshot` + AccessKit subtree grafting) from the **frame path** (Windows D3D11/D3D12 shared GPU texture or DirectComposition shared swap chain, with shared-memory fallback—never raster frames over Vox, never blocking egui's render thread, and zero ambient host access).

---

## 2. Domain types and crate boundaries

All production types follow [AGENTS.md](../../AGENTS.md) (one type per file, Facet-only, `register_thing!`, zero render-thread disk/RPC I/O).

### 2.1 `ExpressionSurface` (`cloud_terrastodon_execution`)

```rust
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
- Added as `#[facet(default)] pub surface: Option<ExpressionSurface>` on `OperationAuthorizationScopeContext` so existing v1 `decision-log.ndjson` entries deserialize unchanged.
- Rules can write predicates combining actor + surface + effects, e.g. allowing human read-only Omnibar navigation automatically while requiring review for mutations or cross-principal tab control.

### 2.2 Registry-backed `UiNode` primitives and Ratatui-style layout constraints (`cloud_terrastodon_shell` / `cloud_terrastodon_registry`)

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum SplitDirection {
    Horizontal,
    Vertical,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum AreaConstraint {
    Fill(u16),
    Percentage(u16),
    Length(u32),
    Min(u32),
    Max(u32),
}

#[derive(Debug, Clone, PartialEq, Eq, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum UiNode {
    Split {
        direction: SplitDirection,
        constraints: Vec<AreaConstraint>,
        children: Vec<UiNode>,
    },
    Table(TableViewNode),
    Status(StatusViewNode),
    Card(CardViewNode),
    List(ListViewNode),
    Text(TextViewNode),
    Icon(IconRef),
    /// Collapsible/invokable embedded notebook cell representing a parameterized action (HTTP POST).
    /// Rendering never executes the command; clicking expands/submits through Authorization Engine v2.
    ActionCell(ActionCellNode),
}
```
- Widget constructors are registered via `ContractRegistration` / `register_thing!` so both built-in commands (`ui split`, `table`, `ui status`, `ui card`, `ui action-cell`) and CTMP mod descriptors target the same versioned Facet vocabulary.
- Any Omnibar expression whose output is not already a `UiNode` automatically wraps via reflected fallback (`Vec<T>` → `UiNode::Table`, scalar/struct → `UiNode::Card`).

### 2.3 Per-tab `TabUiState` and CLI control surface (`cloud_terrastodon_shell` + `cloud_terrastodon_ui_egui`)

```rust
#[derive(Debug, Clone, PartialEq, Facet)]
pub struct ScrollState {
    pub offset_x: f32,
    pub offset_y: f32,
    pub viewport_width: f32,
    pub viewport_height: f32,
    pub content_width: f32,
    pub content_height: f32,
}

#[derive(Debug, Clone, PartialEq, Facet)]
pub struct TabUiState {
    pub tab_id: String,
    pub generation: u64,
    pub title: String,
    pub address: String,
    pub is_active: bool,
    pub scroll: ScrollState,
    #[facet(default)]
    pub focused_node: Option<String>,
    #[facet(default)]
    pub hovered_node: Option<String>,
    #[facet(default)]
    pub selected_ids: Vec<String>,
    #[facet(default)]
    pub search_query: String,
    #[facet(default)]
    pub sort_column: Option<String>,
    #[facet(default)]
    pub sort_ascending: bool,
    #[facet(default)]
    pub expanded_action_cells: Vec<String>,
    #[facet(default)]
    pub semantics: Option<PaneSemanticsSnapshot>,
}
```

- **CLI / shell commands** (routed through `WindowControl` off the UI thread and governed by Authorization Engine v2):
  - `ui tab list` — returns `Vec<TabUiSummary>` across all open panes/tabs.
  - `ui tab state show <tab_id>` — returns disclosure-filtered `TabUiState` (respecting Phase 2.1 `DisclosurePolicy`: e.g. an agent can inspect scroll/selection/focus without seeing private labels from hidden data).
  - `ui tab state patch <tab_id> ...` — applies a validated Facet field patch (such as `search_query`, `sort_column`, `selected_ids`, `scroll.offset_y`, `expanded_action_cells`).
  - Ergonomic helpers compiling down to typed patches/actions: `ui tab scroll <tab_id> (--fraction <0..1> | --offset <px> | --delta <px>)`, `ui tab focus <tab_id> <node_id>`, `ui tab select <tab_id> <item_id>...`, `ui tab invoke <tab_id> <generation> <node_id> <action>`.
- **Non-escalation invariant:** `ui tab invoke` and `ui tab state patch` can expand an `ActionCell` or trigger a UI interaction, but executing the underlying operation always creates an `OperationAuthorizationDecisionRequest` carrying the true `CallerPrincipal` (e.g. `AgentChat`) — never forging `CallerPrincipal::Human` or auto-clicking an approval button.

### 2.4 Unified Facet accessibility & inspection semantics (`PaneSemanticsSnapshot`)

```rust
#[derive(Debug, Clone, PartialEq, Facet)]
pub struct PaneSemanticsSnapshot {
    pub generation: u64,
    pub revision: u64,
    pub root: String,
    #[facet(default)]
    pub focused: Option<String>,
    pub nodes: Vec<SemanticNode>,
}

#[derive(Debug, Clone, PartialEq, Facet)]
pub struct SemanticNode {
    pub id: String,
    pub role: SemanticRole,
    pub name: String,
    /// Disclosure tag for this label so AccessKit/UIA can read it to screen readers
    /// while agent inspection strips `Hidden` labels unless separately declassified.
    #[facet(default)]
    pub name_disclosure: DisclosurePolicy,
    pub bounds_in_pane: [f32; 4], // [x, y, width, height]
    #[facet(default)]
    pub selected: bool,
    #[facet(default)]
    pub expanded: Option<bool>,
    #[facet(default)]
    pub children: Vec<String>,
    #[facet(default)]
    pub actions: Vec<SemanticActionKind>,
}

#[derive(Debug, Clone, PartialEq, Eq, Facet)]
pub struct SemanticAction {
    pub generation: u64,
    pub node_id: String,
    pub kind: SemanticActionKind,
    #[facet(default)]
    pub value: Option<String>,
}
```
- **Single source, dual views:**
  1. **Desktop accessibility (AccessKit → Windows UIA):** Publishes full human-facing `name`, `role`, `bounds_in_pane` (translated to host window coordinates), `selected`/`expanded` state, and supported actions.
  2. **Agent inspection (`ui tab state show`):** Strips any `name` whose `name_disclosure == DisclosurePolicy::Hidden` (replacing with a redacted placeholder while keeping `id`, `role`, `selected`, `bounds`, and `actions` inspectable).
- **Generation safety:** Closing, navigating, or reloading a tab/guest increments `generation` and removes the previous subtree so stale `SemanticAction` messages fail closed immediately.

### 2.5 Expression-driven left navigation (`NavEntrySpec` + cached `NavEntrySnapshot`)

```rust
#[derive(Debug, Clone, PartialEq, Eq, Facet)]
pub struct NavEntrySpec {
    pub id: String,
    pub source: NavEntrySource, // BuiltIn | UserPinned | ModContributed { mod_key }
    pub default_label: String,
    pub default_icon: IconRef,
    /// Optional read-only shell expression returning `NavEntryPresentation`
    /// (`label`, `icon`, `badge`, `visible`) evaluated asynchronously off the UI thread.
    #[facet(default)]
    pub presentation_expression: Option<String>,
    /// Read-only Omnibar expression or native target opened on click.
    pub target_expression: String,
}
```
- An off-UI-thread `NavSnapshotWorker` evaluates expression-driven `NavEntrySpec`s on startup, mod reload, explicit refresh, or subscribed state-revision bumps and publishes an immutable `Arc<Vec<NavEntrySnapshot>>`.
- `portal_navigation` reads only the cached `Arc<Vec<NavEntrySnapshot>>` (O(1), zero disk/RPC I/O on the render thread), preserving drag-reorder persistence and horizontal + vertical collapse states.

---

## 3. Explicit state machines

### 3.1 Generalized Omnibar & `OperationPage` lifecycle (GET vs. POST safety)

```mermaid
stateDiagram-v2
    [*] --> Idle: Tab opened or restored from history (zero provider/remote calls)
    Idle --> Authoring: User expands multi-line Omnibar/Studio editor
    Authoring --> Idle: Edit cancelled or syntax error persisted inline

    Idle --> ValidatingAddress: Navigate / Refresh / Approved run requested
    Authoring --> ValidatingAddress: Submit expression
    ValidatingAddress --> RejectedMutation: Top-level Omnibar expression has Write effects (must use ActionCell / Notebook)
    ValidatingAddress --> Authorizing: Read-only pipeline verified -> attach surface=Omnibar

    Authorizing --> AwaitingApproval: Authorization Engine v2 returns Ask (e.g. mod provider or unpermitted source)
    Authorizing --> Denied: Authorization Engine v2 denies (zero provider/remote calls)
    AwaitingApproval --> Denied: Human submits Deny
    AwaitingApproval --> Loading: Human submits Permit

    Authorizing --> Loading: Permitted (e.g. human read-only Omnibar rule or active grant)
    Loading --> Rendered: Off-UI-thread execution returns UiNode (or reflected fallback) + ValueProvenance
    Loading --> Failed: Execution error (persisted inline with Retry)
    Loading --> Cancelled: User clicks Cancel or tab navigates away

    Rendered --> ActionCellExpanded: User clicks embedded ActionCell (HTTP POST widget)
    ActionCellExpanded --> Rendered: Inner notebook cell executes under its own Authorization Engine v2 cycle
    Rendered --> ValidatingAddress: Explicit Refresh or filter/expression edit
    Rendered --> [*]: Tab closed (generation incremented; live handles dropped)
```

### 3.2 Expression-driven left navigation snapshot lifecycle

```mermaid
stateDiagram-v2
    [*] --> DefaultSnapshot: Immediate static fallback (default_label + default_icon; zero render blocking)
    DefaultSnapshot --> EvaluatingAsync: Background NavSnapshotWorker triggered (startup / mod change / invalidation)
    EvaluatingAsync --> CachedSnapshot: Read-only presentation expressions complete -> atomic Arc swap + request_repaint()
    EvaluatingAsync --> DefaultSnapshot: Expression denied or failed -> retain default + inline diagnostic tooltip
    CachedSnapshot --> EvaluatingAsync: Mod catalogue revision or subscribed state changed
    CachedSnapshot --> CachedSnapshot: Every egui frame reads Arc snapshot in O(1)
```

### 3.3 Tab / guest semantics & stale-action invalidation lifecycle

```mermaid
stateDiagram-v2
    [*] --> ActivePane: Open tab / pane (generation = G, revision = 0)
    ActivePane --> ActivePane: State change / scroll / selection -> revision += 1 -> update AccessKit subtree & TabUiState
    ActivePane --> ActionRejected: Incoming SemanticAction or ui tab patch has generation != G
    ActivePane --> ActionDispatched: generation == G & Authorization Engine v2 permits -> route through same handler as mouse/keyboard
    ActionDispatched --> ActivePane: Handler updates TabUiState (never impersonates human approval)
    ActivePane --> Disposed: Tab closed, navigated, or guest crashed/reloaded -> generation = G + 1, remove AccessKit subtree
    Disposed --> [*]
```

---

## 4. Phased implementation slices (for execution after all Track 2 specs are complete)

1. **Slice 2.3a — `ExpressionSurface` + generalized read-only `OperationAddress` + first mod vertical proof (`Status` page):**
   - Add `ExpressionSurface` to `OperationAuthorizationScopeContext`.
   - Lift the `azure resource-group list` whitelist in `OperationAddress` to any registered read-only CT shell pipeline.
   - Prove the first CTMP guest slice: mod-contributed Vox `Status` page with explicit `Refresh` action (zero provider calls on discovery/open/restore/repaint; zero connection on denied/stale permit; exactly one call on approved refresh; zero model-context leakage without disclosure).
2. **Slice 2.3b — Multi-line Omnibar Studio editor + Ratatui-style `UiNode` primitives & embedded `ActionCell`:**
   - Add shared multi-line expression editor to the Omnibar.
   - Implement registered `UiNode` primitives (`Split`, `Table`, `Status`, `Card`, `List`, `Text`, `Icon`, `ActionCell`) and automatic reflected rendering for plain domain `CliOutput` values.
   - Migrate first wave of inventory pages (e.g. Resource Groups, Subscriptions) onto read-only Omnibar expressions with embedded `ActionCell` widgets for mutations.
3. **Slice 2.3c — Per-tab reflected `TabUiState`, `PaneSemanticsSnapshot` (AccessKit + disclosure-filtered agent view), and `ui tab *` CLI commands:**
   - Implement independent per-tab `TabUiState` (including scroll offsets/extents, focus, hover, selection, filters/sort) and `ui tab list | state show | state patch | scroll | focus | select | invoke`.
   - Prove the dual-view semantics contract on a host-rendered interactive list + toolbar (AccessKit/UIA navigation, stale `generation` rejection, hidden-label redaction for agents, and approval non-impersonation).
4. **Slice 2.3d — Expression-driven left navigation (`NavEntrySpec` + async `NavSnapshotWorker`), Chrome layout seam, and remaining UX polish:**
   - Unify built-in, user-pinned, and mod-contributed left-nav entries onto `NavEntrySpec` with off-UI-thread `NavEntrySnapshot` caching (zero render-thread I/O).
   - Expose the outer Chrome layout expression as an inspectable read-only view controlling Main Nav, Tab Bar, Omnibar, Status Dock, and Split Panes.
   - Close remaining Track 1 / Dec 14 UI polish gaps cleanly on the unified views: Chats inventory search/sort/delete/archive (`durable_chat.rs`), brand-new profile `Update built-ins` button enablement (`mod_manager.rs`), and folding unchanged raw transitions in the Rich revision slider.

*(Tier 3 — Windows D3D11/D3D12 shared texture or DirectComposition isolated guest canvas + AccessKit subtree grafting — remains an explicitly scoped future phase once a real custom-canvas guest justifies it.)*

---

## 5. Verification gates

- Discovery, tab open/restore, and steady-state repaints perform **zero** provider connections and **zero** synchronous disk I/O (verified by headless multi-frame egui tests).
- Denied or stale permits on mod-contributed `OperationPage`s perform zero provider connections; an approved refresh runs once; human-viewed results never enter model context without separate disclosure.
- Two tabs opened to the same `OperationAddress` scroll, filter, and select independently; `ui tab state show` and `ui tab scroll --fraction 0.5` inspect and update the target tab cleanly.
- `PaneSemanticsSnapshot` rejects stale `generation` actions after reload/close, strips `Hidden` labels from agent views while keeping them visible to AccessKit/UIA, and never allows reflected actions to forge human approvals.
- Omnibar rejects top-level write pipelines and routes mutations through embedded `ActionCell` widgets governed by Authorization Engine v2.
- `./check-all.ps1` exits 0 cleanly.
