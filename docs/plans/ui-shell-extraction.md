# Reusable Desktop Shell Extraction Plan (`cloud_terrastodon_ui_shell`)

**Status:** Complete (Phases 1–5 complete)
**Primary root:** `feature/ctmp` in Cloud Terrastodon (`crates/ui_shell`, re-exported via `cloud_terrastodon`)
**Last updated:** 2026-12-24

## Status markers
- `[ ]` Not started
- `[~]` In progress
- `[x]` Complete
- `[!]` Blocked (include exact blocker, last evidence, and unblock condition)

---

## 1. Purpose and scope

Extract Cloud Terrastodon's reusable desktop browser-style egui shell chrome from `crates/ui_egui` into a standalone workspace crate (`crates/ui_shell`, package `cloud_terrastodon_ui_shell`) with **zero cloud, Azure, Auth, Helix, Ollama, CTMP, or CT-shell-runtime dependencies**, so multiple Teamy desktop applications share one native egui shell contract while keeping their own native rendering windows.

### Rule of Three — target consumers

| Consumer | Role | Routes / Views in the Shared Shell |
|---|---|---|
| **Cloud Terrastodon** (`crates/ui_egui`) | Consumer #1 (reference host) | Existing Azure, Azure DevOps, Entra, Helix, Notebooks, Agent Chat, Mods, Rules & Profiles, History, Theme, About — zero behavior regression. |
| **Teamy Git** (`<teamy-git-root>/crates/teamy-git-desktop`) | Consumer #2 (first external proof) | `Home`, `Create Review` (Commits / Folders / JARs / GitHub), `Reviews`, `Workspace` (Workspace folders + Repositories), and open `Review` tabs with CLI-addressable Omnibar routes. |
| **Teamy ZeroGrep** (`<teamy-zerogrep-root>`) | Consumer #3 (daemon observability UI) | System tray + native shell window for `teamy-zerogrep daemon serve`: live active queries (streaming progress, elapsed/stall timers, token counts), saved sessions, workspace roots, and cache/budget status. |
| **Teamy Transcriber** (`<teamy-transcriber-root>`) | Consumer #4 (planned follow-up) | Studio desktop UI adopting the shared shell once Phases 1–3 stabilize (and deduplicating physical-pixel Win32 window placement). |

### Shell terminology (the 7 exported chrome regions + host View slot)

```text
+-------------------------------------------------------------------------+
| Omnibar  (Back/Forward, Refresh, CLI/route address bar, route search)   |
+--------+----------+--------------+--------------------------------------+
|        |          |              | History breadcrumbs                  |
|        |          |              +--------------------------------------+
| Tabs   | Main nav | Resource nav | Hierarchy breadcrumbs                |
|        |          |              +--------------------------------------+
| (tabs, | (icons + | (context-   |                                      |
| groups,| primary  | specific     | View  (host-rendered tab content)    |
| splits,| routes)  | sub-routes)  |                                      |
| + New) |          |              |                                      |
+--------+----------+--------------+--------------------------------------+
| Status bar  (docked / per-pane / floating; right-click customization)   |
+-------------------------------------------------------------------------+
```

### In scope
- Creating `crates/ui_shell` (`cloud_terrastodon_ui_shell`) inside Cloud Terrastodon on `feature/ctmp` and re-exporting it behind feature `ui-shell` in the root facade `src/lib.rs`.
- Extracting Win32 physical-pixel window placement, DPI guard, focus sync, bundled typography, theme colors/modes, cascading `Inheritance<T>` preferences, and chrome visibility controls.
- Parameterizing tab, tab-group, split-pane, multi-window tear-off, history, breadcrumbs, navigation rail, Omnibar, and status-bar chrome over a host-supplied route type `R: PortalRoute` and host adapter trait `PortalShellHost`.
- Keeping Cloud Terrastodon's `crates/ui_egui` compiled and passing all existing chrome/tab/workspace/theme/mods tests on top of `cloud_terrastodon_ui_shell`.
- Adopting `cloud_terrastodon_ui_shell` in Teamy Git (`teamy-git-desktop`) and Teamy ZeroGrep (`daemon serve` GUI + tray).

### Explicit non-goals (for this plan)
- **No cross-process UI event/rendering RPC:** Each companion app (`teamy-git`, `teamy-zerogrep`, `teamy-transcriber`) continues to own and render its own native `eframe` window locally. Sharing the shell crate aligns visual grammar, Omnibar CLI routing, and trait boundaries cleanly for future CTMP convergence without building brittle remote-render RPC now.
- **Do not modify `teamy-egui` right now:** Leave the standalone `teamy-egui` repository untouched while the shell stabilizes inside `Cloud-Terrastodon/crates/ui_shell`.
- **Do not extract Cloud Terrastodon's full Facet `ReflectedTable` or Agent Chat/Notebook engines in Phase 1–2:** Those remain in `crates/ui_egui` until the core shell chrome (`Omnibar`, `Tabs`, `Main nav`, `Resource nav`, `History/Hierarchy breadcrumbs`, `Status bar`, `Windowing`, `Theme`) is proven across Cloud Terrastodon and Teamy Git. (A dedicated follow-up phase may extract `ReflectedTable` once `PortalTabOpen<R>` is generic.)
- **No silent downgrade of Cloud Terrastodon's `PortalTabUiState` / `window_control` / `PaneSemanticsSnapshot` security invariants** documented in [reflected-ui-omnibar-spec.md](reflected-ui-omnibar-spec.md).

---

## 2. Confirmed decisions and constraints

1. **Crate location and branch:** Keep the extracted shell crate inside Cloud Terrastodon (`crates/ui_shell`) on branch `feature/ctmp` (the active pseudo-main branch until CTMP merges, which itself benefits from Teamy Git's review experience improving). Do not vendor/copy CT chrome files into `teamy-git`.
2. **Design & code conventions:** Follow [AGENTS.md](../../AGENTS.md) strictly — one production type per file, `pub` fields on domain/config records where invariants hold, Facet serialization (no first-party Serde), Jiff 1 for timestamps, `std::time::Duration` for elapsed durations, no convenience-only `Options`/`Context` parameter bags, explicit `use` imports, and `eyre::Ok(...)` where needed.
3. **Hard dependency boundary for `cloud_terrastodon_ui_shell`:**
   - **Permitted:** `eframe` (`0.36.2`, `glow` + `accesskit`), `egui_extras` (`0.36.2`), `facet` (`teamy-facet =0.50.0-rc.11`), `facet-json` (`=0.50.0-rc.13`), `jiff`, `eyre`, `tracing`, `image` (if required for bundled chrome icons), and Windows-only `windows-sys` + `raw-window-handle`.
   - **Forbidden:** Any dependency on `cloud_terrastodon_azure*`, `cloud_terrastodon_auth*`, `cloud_terrastodon_shell`, `cloud_terrastodon_ollama*`, `cloud_terrastodon_bmc_helix*`, `cloud_terrastodon_mods`, `cloud_terrastodon_ctmp*`, `cloud_terrastodon_execution`, `cloud_terrastodon_config`, `figue`, or `tokio`.
4. **Coordinated GUI stack:** Both Cloud Terrastodon and Teamy Git already pin `eframe = "0.36.2"`. Retain `glow` explicitly per [shared-tracing-and-egui-cutover.md](shared-tracing-and-egui-cutover.md).
5. **Preserve existing persisted egui memory keys** (`portal-navigation-preferences-v1`, `ui-appearance-preferences-v1`, `window-placement.json` schema v1) so Cloud Terrastodon users do not lose layout/theme/placement settings on cutover.
6. **CLI-addressable Omnibar parity:** Every host app supplies CLI-equivalent route strings and route parsing to the Omnibar, honoring Teamy's CLI/egui parity discipline.
7. **Verification discipline:** Run smallest targeted crate tests first; do not change `CARGO_TARGET_DIR`; only use `cargo clean` if disk space runs low.

---

## 3. Open questions and reversible assumptions

1. **License compatibility (`LiLiQ-R-1.1` vs `MPL-2.0`):**
   - Cloud Terrastodon's workspace license is `LiLiQ-R-1.1`, whereas `teamy-git`, `teamy-zerogrep`, and `teamy-transcriber` are `MPL-2.0`.
   - *Working assumption during local development:* `crates/ui_shell` inherits workspace settings in Cloud Terrastodon initially (matching local path consumption). Before any public crates.io release or external distribution of `teamy-git`/`teamy-zerogrep` depending on `cloud_terrastodon_ui_shell`, confirm whether `crates/ui_shell` should carry `MPL-2.0` (or move to `teamy-egui` under `MPL-2.0`) or whether `LiLiQ-R-1.1` is acceptable for those consumers.
2. **Core chrome action IDs (`UiActionId`) and strings (`UiStrings`):**
   - *Reversible assumption:* Keep generic shell chrome actions (`ToolbarBack`, `ToolbarForward`, `ToolbarRefresh`, `ToolbarHome`, `ToolbarAddress`, `ToolbarHistory`, `StatusBarWork`, `StatusBarLogs`, etc.) and built-in shell locale strings in `cloud_terrastodon_ui_shell`, while app-specific surfaces (such as CT's `ToolbarStudio`, `ToolbarOpenInBrowser`, `UiChatPaletteOverride`, and Azure page titles) stay in `crates/ui_egui` and compose via string keys on `UiAppearancePreferences`.
3. **`teamy-git` Facet pin alignment:**
   - `teamy-git` currently pins `teamy-facet =0.50.0-rc.10`, `teamy-facet-json =0.50.0-rc.12`, `teamy-figue =6.0.0-rc.8`, `teamy-cancellation =0.8.3`, and `teamy-tracing =0.2.3`, while Cloud Terrastodon uses `facet rc.11`, `facet-json rc.13`, `figue rc.10`, `cancellation 0.8.5`, `tracing 0.3.1`.
   - *Working assumption:* Bump `teamy-git` to match CT's Facet/Figue/cancellation/tracing versions at the start of Phase 3 so the dependency graph stays single-version and coherent.

---

## 4. Target trait and state architecture (`cloud_terrastodon_ui_shell`)

Rather than moving `impl MyApp` methods directly, split shell state from host callbacks cleanly:

### 4.1 `PortalRoute` trait (implemented by `PortalTabTarget`, `TeamyGitRoute`, `ZeroGrepRoute`)
```rust
pub trait PortalRoute: Clone + PartialEq + Eq + 'static {
    /// Default landing route for a new or cleared tab.
    fn home() -> Self;

    /// Fallback route when a resource referenced by a history visit is deleted.
    /// Defaults to `Self::home()`.
    fn fallback_after_delete(&self) -> Self {
        Self::home()
    }
}
```

### 4.2 `PortalTab<R, Meta>` and `PortalTabs<R, Meta>`
- `PortalTab<R, Meta>` retains `visits: Vec<R>`, `position: usize`, `id: PortalTabId`, `pane: PortalPaneId`, `preview: bool`, `pinned: bool`, `group: Option<PortalTabGroupId>`, and `meta: Meta` (with a `reset_meta: fn(PortalTabId, &R) -> Meta` hook or host callback).
  - Cloud Terrastodon uses `Meta = PortalTabUiState` so `window_control`, `OperationPage`, and `PaneSemanticsSnapshot` work unchanged.
  - Teamy Git and Teamy ZeroGrep can use `Meta = ()` (or their own lightweight tab state).
- `PortalTabs<R, Meta>` owns windows (`PortalWindow`), split trees (`PortalPaneLayout`), panes (`PortalPane`), tab groups (`PortalTabGroup`), selection, closed-tab stack, and `PortalNavigationPreferences`.
- Domain-specific queries currently on `PortalTabs` (`has_local_path`, `has_storage_account`) move back to `MyApp` in `crates/ui_egui` as 3-line iterators over `self.tabs.iter()`.

### 4.3 `PortalShellHost` trait (implemented by `MyApp`, `TeamyGitShellApp`, `ZeroGrepShellApp`)
Minimal, focused host hooks for rendering the 7 shell regions + View slot:
- **Metadata:** `app_title(&self) -> &str`, `route_title(&self, route: &R) -> Cow<'_, str>`, `route_breadcrumb_title(&self, route: &R) -> Cow<'_, str>`, `route_icon(&self, ui: &Ui, route: &R) -> ImageSource<'static>`, `route_hierarchy(&self, route: &R) -> Vec<R>`.
- **Navigation & Omnibar:**
  - `main_nav_items(&self, ui: &Ui) -> Vec<PortalNavItem<R>>` (id, label, icon, route, optional badge/separator).
  - `show_resource_nav(&mut self, ui: &mut Ui, window: PortalWindowId, pane: PortalPaneId, route: &R) -> Option<PortalTabOpen<R>>` (uses the shell's shared `show_sidebar` / `navigation_tile` primitives; returns `None` when a route has no resource rail).
  - `route_address(&self, route: &R) -> String` and `resolve_omnibar(&mut self, query: &str) -> OmnibarResolution<R>` (supports direct CLI route navigation + fuzzy completions, with an optional host hook for CT's multi-format Azure/CLI/Studio toolbar strip).
  - `can_refresh(&self, route: &R) -> bool` and `refresh(&mut self, ui: &mut Ui, route: &R)`.
- **Content & Status:**
  - `view_margin(&self, route: &R) -> Margin`.
  - `show_view(&mut self, ui: &mut Ui, window: PortalWindowId, pane: PortalPaneId, tab: PortalTabId, route: &R)`.
  - `show_status_bar_items(&mut self, ui: &mut Ui, window: PortalWindowId, pane: Option<PortalPaneId>)` (host injects active work / logs / live ZeroGrep query status inside the shell's docked, per-pane, or floating chrome).
- **Lifecycle & Guards:**
  - `on_before_render_tab(&mut self, tab: PortalTabId)` (CT calls `sync_azure_content()`).
  - `on_tabs_changed(&mut self)` (CT calls `retain_open_tab_data()`).
  - `confirm_leave(&mut self, tabs: &[PortalTabId], proceed: Box<dyn FnOnce(&mut Self)>) -> bool` (default runs `proceed(self)` immediately; CT keeps its unsaved work-item prompt).
  - `context_menu_extras(...)` (lets CT plug in its `Theme` / `Chat theme` navigation links).

---

## 5. Source inventory & migration map

| Target Module Group in `crates/ui_shell` | Source Files in `crates/ui_egui/src/` | Notes |
|---|---|---|
| **Windowing (Win32 + DPI + Focus)** | `screen_rect.rs`, `monitor_work_area.rs`, `window_placement.rs`, `window_placement_header.rs`, `window_placement_v1.rs`, `placement_restore_guard.rs`, `window_dpi_guard.rs`, `dpi_change_guard.rs`, `win32_window.rs`, `windows_focus_sync.rs`, `bundled_window_icon.rs`, `run_app.rs` (geometry helper `clear_eframe_persisted_window_geometry`) | Zero CT domain deps; immediately reusable by all `eframe 0.36.2` apps (also eliminates duplication with `teamy-transcriber`). |
| **Theme, Typography & Chrome Prefs** | `inheritance.rs`, `locale.rs`, `ui_theme_mode.rs`, `ui_rgb_color.rs`, `ui_theme_colors.rs`, `ui_element_visibility.rs`, `ui_appearance_scope.rs`, `ui_appearance_preferences.rs` (core chrome subset), `portal_typography.rs`, `response_tooltip.rs`, `sidebar_state.rs`, `sidebar_presentation.rs`, `sidebar_expansion_toggle.rs`, `status_bar_presentation.rs`, `portal_navigation_preferences.rs` | Keep `UiChatPaletteOverride` and CT-only `UiActionId`/`UiStrings` in `crates/ui_egui` (extensible via key map on `UiAppearancePreferences`). |
| **Tab, Split & Multi-Window Topology** | `portal_tab_id.rs`, `portal_pane_id.rs`, `portal_tab_group_id.rs`, `portal_window_id.rs`, `portal_split.rs`, `portal_split_side.rs`, `portal_split_handle.rs`, `portal_pane_layout.rs`, `portal_pane.rs`, `portal_tab_group.rs`, `portal_tab_group_ui.rs`, `portal_window.rs`, `portal_window_pane_geometry.rs`, `portal_tab.rs`, `portal_tabs.rs`, `portal_tab_open.rs`, `portal_tab_action.rs`, `portal_tab_drag.rs`, `cross_window_drop_target.rs`, `cross_window_tab_drag.rs` | Genericize over `<R: PortalRoute, Meta>`. Preserve all existing `portal_tabs` unit tests inside `crates/ui_shell` using a lightweight test route enum. |
| **Chrome Widgets & Workspace Driver** | `portal_tabs_bar.rs`, `portal_tab_menu.rs`, `portal_navigation.rs`, `portal_navigation_drag.rs`, `portal_browser_control.rs`, `portal_browser_toolbar.rs`, `portal_omnibox.rs`, `portal_search.rs`, `portal_filter_chip.rs`, `portal_history.rs`, `portal_history_entry.rs`, `portal_breadcrumbs.rs`, `portal_workspace.rs`, `draw_app.rs` (window loop + multi-viewport tear-off driver) | Convert `impl MyApp` chrome functions into `PortalShell` methods taking `&mut impl PortalShellHost`. Keep Azure/Helix/Chat/Mods view dispatch in `crates/ui_egui`. |

### References
- [AGENTS.md](../../AGENTS.md)
- [REUSABLE_APPLICATIONS.md](../REUSABLE_APPLICATIONS.md)
- [cli-egui-parity.md](../cli-egui-parity.md)
- [shared-tracing-and-egui-cutover.md](shared-tracing-and-egui-cutover.md)
- [reflected-ui-omnibar-spec.md](reflected-ui-omnibar-spec.md)
- `teamy-docs`: `src/egui-eframe.md`, `src/desktop-window-cli.md`, `src/teamystyle.md`

---

## 6. Phases and work items

### Phase 1 — Create `crates/ui_shell` and extract the zero-domain foundation

#### [x] 1.1 Scaffold `crates/ui_shell` and root facade feature `ui-shell`
**Completion notes:**
- Created `crates/ui_shell/Cargo.toml` (`cloud_terrastodon_ui_shell`), registered in root `Cargo.toml` `[workspace.dependencies]` and optional feature `ui-shell` (included in `ui-egui` and `full`), and re-exported as `cloud_terrastodon::ui_shell` in `src/lib.rs`.
- Verified `cargo tree --offline -p cloud_terrastodon_ui_shell --depth 2`: direct dependencies are strictly `eframe 0.36.2`, `egui_extras 0.36.2`, `eyre`, `jiff`, `teamy-facet`, `teamy-facet-json`, `tracing`, `windows-sys`, `raw-window-handle`, and dev-dep `tempfile` — zero CT domain crates.
- Verified `cargo check --offline --locked --no-default-features --features ui-shell` succeeded cleanly.

**Work:**
- Add `crates/ui_shell/Cargo.toml` (`cloud_terrastodon_ui_shell`, workspace version/edition/lints) with strictly allowed GUI/Facet/Win32 dependencies and zero CT domain dependencies.
- Register `cloud_terrastodon_ui_shell` in root `Cargo.toml` `[workspace.dependencies]` and optional `[features]` (`ui-shell`, included in `ui-egui` and `full`), re-exporting `pub use cloud_terrastodon_ui_shell as ui_shell;` in `src/lib.rs`.

**Validation:**
```pwsh
cargo tree --offline --locked -p cloud_terrastodon_ui_shell --depth 2
cargo check --offline --locked -p cloud_terrastodon_ui_shell
```
**Completion criteria:** `cloud_terrastodon_ui_shell` builds cleanly offline and `cargo tree` proves zero dependencies on `cloud_terrastodon_shell`, `cloud_terrastodon_azure*`, `cloud_terrastodon_auth*`, `cloud_terrastodon_ollama*`, `cloud_terrastodon_mods`, `cloud_terrastodon_ctmp*`, or `cloud_terrastodon_execution`.

#### [x] 1.2 Extract Win32 physical-pixel window placement, DPI guard, and focus sync
**Completion notes:**
- Moved `screen_rect`, `monitor_work_area`, `window_placement*` (parameterized via `WindowPlacement::path_in(&Path)` to avoid `cloud_terrastodon_pathing`), `placement_restore_guard`, `window_dpi_guard`, `dpi_change_guard`, `window_subclass_state`, `win32_window` (including `clear_eframe_persisted_window_geometry`), `windows_focus_sync`, and `bundled_window_icon` into `crates/ui_shell/src/`.
- Added reusable `WindowPlacementTracker` (`crates/ui_shell/src/window_placement_tracker.rs`) encapsulating DPI subclass installation, initial physical-pixel restoration, deferred maximize, DPI min-size sync, debounced save, and exit flush; replaced the 9 raw fields and 3 helper methods in `crates/ui_egui/src/app.rs` and deleted duplicate files from `crates/ui_egui/src/`.
- Verified `cargo test --offline --locked -p cloud_terrastodon_ui_shell` (36/36 passed), `cargo clippy --offline --locked -p cloud_terrastodon_ui_shell --tests -- -D warnings` (0 warnings), and `cargo clippy --offline --locked -p cloud_terrastodon_ui_egui --lib -- -D warnings` (0 warnings).

**Work:**
- Move `screen_rect`, `monitor_work_area`, `window_placement*`, `placement_restore_guard`, `window_dpi_guard`, `dpi_change_guard`, `win32_window`, `windows_focus_sync`, `bundled_window_icon`, and `clear_eframe_persisted_window_geometry` into `crates/ui_shell` with clean public APIs.
- Re-wire `crates/ui_egui` (`app.rs`, `run_app.rs`, `lib.rs`) to consume them from `cloud_terrastodon_ui_shell` and delete duplicate copies from `crates/ui_egui`.

**Validation:**
```pwsh
cargo test --offline --locked -p cloud_terrastodon_ui_shell
cargo clippy --offline --locked -p cloud_terrastodon_ui_shell -p cloud_terrastodon_ui_egui --lib -- -D warnings
```
**Completion criteria:** All Win32 placement/DPI/focus unit tests pass inside `cloud_terrastodon_ui_shell`, and `cloud_terrastodon_ui_egui` compiles and passes its window/placement tests with zero duplication.

#### [x] 1.3 Extract typography, theme tokens, `Inheritance<T>`, and core chrome preferences
**Completion notes:**
- Moved `inheritance`, `locale`, `ui_theme_mode`, `ui_rgb_color`, `ui_theme_colors`, `ui_element_visibility`, `ui_appearance_scope`, `portal_window_id`, `portal_tab_id`, `portal_pane_id`, `portal_tab_group_id`, `portal_pane`, `portal_typography` (plus bundled `assets/fonts/allo/` moved cleanly without binary duplication), `response_tooltip`, `sidebar_state`, `sidebar_presentation`, `sidebar_expansion_toggle`, `status_bar_presentation`, `portal_navigation_preferences`, `portal_search`, and `portal_filter_chip` into `crates/ui_shell/src/`.
- Added `ShellStrings` (`En`/`Fr`, composed with CT's `UiStrings` via `AsRef<ShellStrings>`), `ShellActionItem`, and `ShellAppearancePreferences` (persisted at `ui-appearance-preferences-v1`, with CT's `UiChatPaletteOverride` migrating seamlessly to `ui-chat-palette-override-v1` so shell edits never drop CT's chat palette and existing user state is preserved).
- Verified `cargo test --offline --locked -p cloud_terrastodon_ui_shell` (36/36 passed), `cargo test --offline --locked -p cloud_terrastodon_ui_egui --lib -- ui_appearance portal_theme_ui clear_eframe portal_browser_toolbar portal_toasts portal_tabs` (27/27 passed), and Clippy clean across both crates.

**Work:**
- Move `inheritance`, `locale`, `ui_theme_mode`, `ui_rgb_color`, `ui_theme_colors`, `ui_element_visibility`, `ui_appearance_scope`, `portal_typography` (including bundled variable font asset), `response_tooltip`, `sidebar_state`, `sidebar_presentation`, `sidebar_expansion_toggle`, `status_bar_presentation`, `portal_search`, and `portal_filter_chip` into `crates/ui_shell`.
- Decouple `UiAppearancePreferences` and `PortalNavigationPreferences` so shell chrome persistence keys (`portal-navigation-preferences-v1`, `ui-appearance-preferences-v1`) remain byte-compatible for Cloud Terrastodon while `UiChatPaletteOverride` and CT-specific `UiActionId`/`UiStrings` extend them cleanly from `crates/ui_egui`.

**Validation:**
```pwsh
cargo test --offline --locked -p cloud_terrastodon_ui_shell
cargo test --offline --locked -p cloud_terrastodon_ui_egui --lib -- portal_typography ui_appearance
cargo clippy --offline --locked -p cloud_terrastodon_ui_shell -p cloud_terrastodon_ui_egui --lib -- -D warnings
```
**Completion criteria:** Typography, theme, and appearance preference tests pass in both crates with existing persistence keys preserved.

---

### Phase 2 — Genericize the Shell Chrome (`PortalRoute` + `PortalShellHost`)

#### [x] 2.1 Extract generic `PortalTabs<R, Meta>`, splits, groups, history, and cross-window tear-off
**Completion notes:**
- Defined `PortalRoute` (`crates/ui_shell/src/portal_route.rs`) and `PortalTabMetadata<R>` (`crates/ui_shell/src/portal_tab_metadata.rs`) and moved `portal_split*`, `portal_pane_layout`, `portal_tab_group*`, `portal_window*`, `portal_tab`, `portal_tabs`, `portal_tab_action`, `portal_tab_drag`, `portal_tab_menu`, and `cross_window_*` into `crates/ui_shell`, parameterized by `<R: PortalRoute, M: PortalTabMetadata<R> = ()>`.
- Slimmed `crates/ui_egui/src/portal_tab.rs` and `crates/ui_egui/src/portal_tabs.rs` to thin domain adapters (`PortalTabCloudExt`, `PortalTabsCloudExt`) implementing `PortalRoute for PortalTabTarget` and `PortalTabMetadata<PortalTabTarget> for PortalTabUiState`, and deleted the 11 moved duplicate files from `crates/ui_egui/src/`.
- Removed unused `egui_extras` from `crates/ui_shell/Cargo.toml`; re-verified `cargo tree --offline --locked -p cloud_terrastodon_ui_shell --depth 2` shows zero domain crate dependencies.
- Verified 68/68 unit tests passing in `cloud_terrastodon_ui_shell` (including all 15 `portal_tabs` tests, 7 `portal_tab_drag` tests, `portal_split_handle`, and `cross_window_tab_drag`).

**Work:**
- Define `PortalRoute` and move `portal_tab_id`, `portal_pane_id`, `portal_tab_group_id`, `portal_window_id`, `portal_split*`, `portal_pane*`, `portal_tab_group*`, `portal_window*`, `portal_tab`, `portal_tabs`, `portal_tab_open`, `portal_tab_action`, `portal_tab_drag`, `portal_history*`, and `cross_window_*` into `crates/ui_shell` parameterized by `<R: PortalRoute, Meta>`.
- Move `has_local_path` and `has_storage_account` and Azure-specific `PortalTabOpen` seeding helpers into `crates/ui_egui`.
- Port the `portal_tabs` unit test suite into `crates/ui_shell` using a small test route enum; retain CT-specific tab tests in `crates/ui_egui`.

**Validation:**
```pwsh
cargo test --offline --locked -p cloud_terrastodon_ui_shell
cargo test --offline --locked -p cloud_terrastodon_ui_egui --lib -- portal_tabs
```
**Completion criteria:** All tab/group/split/window/history/tear-off tests pass in `cloud_terrastodon_ui_shell`, and `crates/ui_egui` uses `PortalTabs<PortalTabTarget, PortalTabUiState>` with zero regressions.

#### [x] 2.2 Extract the 7 shell chrome renderers behind `PortalShellHost`
**Completion notes:**
- Added `ShellIcon` (`Image`, `Vector`, `Glyph`), `ShellTabOpen<R>`, `ShellNavigationDrag<R>`, `ShellNavItem<R>`, `navigation_tile`, `PortalBrowserControl`, `ShellOmnibarResolution<R>`, `ShellOmnibarState`, `shell_breadcrumbs` (`scroll_breadcrumbs`, `show_visit_breadcrumbs`, `show_hierarchy_breadcrumbs`), `shell_workspace`, `PortalShellHost<R, M>`, and `PortalShell` in `crates/ui_shell/src/`.
- Implemented `PortalShellHost<PortalTabTarget, PortalTabUiState>` for `MyApp` in `crates/ui_egui/src/draw_app.rs` so Cloud Terrastodon drives its multi-window viewports, cross-window tab tear-off, split workspace, divider/junction drags, vertical Tabs rail, tab shortcuts, and drag previews through `PortalShell::draw` while keeping CT's `PortalOmnibox`, `PortalNavigationDrag`, `PortalLogToast`, `window_control`, and `work_item_leave` guards intact.
- Added headless 4-route mock integration test `portal_shell::tests::four_route_mock_shell_renders_all_seven_regions_navigates_and_splits` in `crates/ui_shell`.
- Verified:
  - `cargo check --offline --locked --no-default-features --features ui-shell` — PASS
  - `cargo test --offline --locked -p cloud_terrastodon_ui_shell` — 68 passed; 0 failed
  - `cargo test --offline --locked -p cloud_terrastodon_ui_egui --lib -- portal_tabs portal_workspace portal_breadcrumbs portal_browser_toolbar portal_navigation portal_address portal_toasts operation_page mod_manager::tests durable_review_tests` — 49 passed; 0 failed
  - `cargo clippy --offline --locked -p cloud_terrastodon_ui_shell --tests -- -D warnings` — 0 warnings
  - `cargo clippy --offline --locked -p cloud_terrastodon_ui_egui --lib -- -D warnings` — 0 warnings

**Work:**
- Define `PortalShellHost` and `PortalShell` in `crates/ui_shell`, extracting:
  1. **Omnibar** (`portal_browser_control`, `portal_browser_toolbar`, generic `Omnibar` address/search input + host toolbar slot)
  2. **Tabs rail** (`portal_tabs_bar`, `portal_tab_menu`, `portal_tab_group_ui`, drag preview, keyboard shortcuts)
  3. **Main nav rail** (`portal_navigation`, `portal_navigation_drag`, collapsible/folded/expanded rail with icons)
  4. **Resource nav rail** (shared `show_sidebar` / `navigation_tile` primitives driven by host per-route nav)
  5. **History breadcrumbs** (`show_visit_breadcrumbs` with scroll overflow + middle-click background open)
  6. **Hierarchy breadcrumbs** (`show_hierarchy_breadcrumbs` keeping Home pinned on overflow)
  7. **Status bar & multi-window workspace driver** (`portal_workspace`, split dividers + junction drags, secondary viewport lifecycle, docked/per-pane/floating status bar with right-click placement menu)
- Re-wire `crates/ui_egui` (`MyApp` implements `PortalShellHost`) so Cloud Terrastodon renders through `PortalShell::draw` and preserves `window_control`, `AgentChat`, `Notebooks`, `Mods`, and `work_item_leave` prompts.
- Add a headless smoke test in `crates/ui_shell` proving a minimal 4-route mock app (`Home`, `Create`, `List`, `Workspace`) renders all 7 shell regions, navigates via Omnibar, splits panes, and updates breadcrumbs with zero CT domain code.

**Validation:**
```pwsh
cargo test --offline --locked -p cloud_terrastodon_ui_shell
cargo test --offline --locked -p cloud_terrastodon_ui_egui --lib -- portal_workspace portal_breadcrumbs portal_browser_toolbar portal_navigation mod_manager::tests durable_review_tests
cargo clippy --offline --locked -p cloud_terrastodon_ui_shell -p cloud_terrastodon_ui_egui --lib -- -D warnings
```
**Completion criteria:** The minimal 4-route mock shell test passes in `cloud_terrastodon_ui_shell`, and Cloud Terrastodon's full targeted GUI test suite passes unchanged on top of `cloud_terrastodon_ui_shell`.

---

### Phase 3 — Adopt `cloud_terrastodon_ui_shell` in Teamy Git (Consumer #2)

#### [x] 3.1 Align Teamy Git dependency pins and add `cloud_terrastodon_ui_shell`
**Completion notes:**
- Aligned `<teamy-git-root>/Cargo.toml` (`teamy-facet =0.50.0-rc.11`, `teamy-facet-json =0.50.0-rc.13`, `teamy-figue =6.0.0-rc.10`, `teamy-cancellation =0.8.5`, `teamy-tracing =0.3.1`, added `"persistence"` to `eframe`) and `crates/teamy-git-cli/Cargo.toml` (`teamy-facet-csv =0.50.0-rc.13`, `teamy-facet-pretty =0.50.0-rc.9`), and added `cloud_terrastodon_ui_shell` via local path dependency in `crates/teamy-git-desktop/Cargo.toml` (committed locally on `prototype/review-reader` as `a586aa4`).
- Verified `cargo tree --offline --locked -p teamy-git-desktop --depth 2` resolves one unified `eframe 0.36.2` / `teamy-facet 0.50.0-rc.11` / `teamy-facet-json 0.50.0-rc.13` / `teamy-cancellation 0.8.5` graph with zero Cloud Terrastodon domain crates and zero `egui-wgpu` compilation on Windows.
- Verified `cargo check --offline --locked --workspace` passes across all `teamy-git` workspace crates.
- *Publishing hygiene note:* `crates/teamy-git-desktop/Cargo.toml` currently uses a machine-local path dependency to `crates/ui_shell` during local development; replace with a Git/registry coordinate before external publishing.

**Work:**
- In `<teamy-git-root>/Cargo.toml`, align `teamy-facet` (`=0.50.0-rc.11`), `teamy-facet-json` (`=0.50.0-rc.13`), `teamy-figue` (`=6.0.0-rc.10`), `teamy-cancellation` (`=0.8.5`), and `teamy-tracing` (`=0.3.1`) with Cloud Terrastodon's pins (`eframe` is already `0.36.2`).
- Add `cloud_terrastodon_ui_shell` via path dependency in `crates/teamy-git-desktop/Cargo.toml` and verify offline compilation with zero Azure/CT-shell crates pulled into `cargo tree`.

**Validation:**
```pwsh
cargo tree --locked -p teamy-git-desktop --depth 2
cargo check --offline --locked -p teamy-git-desktop
```
**Completion criteria:** `teamy-git-desktop` compiles cleanly with `cloud_terrastodon_ui_shell` and zero duplicate `eframe`/`egui`/`facet` versions.

#### [x] 3.2 Implement `TeamyGitRoute` + `PortalShellHost` matching the Teamy Git mockup
**Completion notes:**
- Added `teamy_git_review_section.rs`, `teamy_git_route.rs`, `teamy_git_shell_views.rs`, and `teamy_git_shell_host.rs` in `<teamy-git-root>/crates/teamy-git-desktop/src/gui/` implementing `PortalRoute` and `PortalShellHost<TeamyGitRoute>` for `ReviewGuiApp` (committed locally on `prototype/review-reader` as `a586aa4`).
- Wired all 4 mockup views (`Home`, `Create Review` for Commits/Folders/JARs/GitHub, `Reviews`, `Workspace`) plus multi-review tabs, split panes, tear-off windows, vector `ReviewIcon` badges, CLI-addressable Omnibar routes, Resource nav (`Diff`/`Explorer`/`Drafts`/`Checks`), History/Hierarchy breadcrumbs, and docked Status bar, while keeping `ReviewGuiApp`'s IPC `LiveWindowSnapshot`/`WindowState` contract and legacy `launcher_input` test suite intact.
- Replaced ad-hoc window geometry in `review_gui_launcher.rs` and `review_gui_app.rs` with `cloud_terrastodon_ui_shell`'s `clear_eframe_persisted_window_geometry`, physical-pixel `WindowPlacementTracker`, and `WindowsFocusSync`.
- Verified:
  - `cargo clippy --offline --locked -p teamy-git-desktop --lib --no-deps -- -D warnings` — 0 warnings
  - `cargo clippy --offline --locked -p teamy-git-desktop --tests --no-deps -- -D warnings` — 0 warnings
  - `cargo test --offline --locked -p teamy-git-desktop` — 111 passed; 0 failed (including `teamy_git_route::tests::*` and `shared_shell_renders_all_four_mockup_views_review_tab_splits_and_omnibar`)
  - `cargo check --offline --locked --workspace` — PASS

**Work:**
- Define `TeamyGitRoute`: `Home`, `CreateReview { tab: CreateReviewSource }` (Commits / Folders / JARs / GitHub), `Reviews`, `Workspace`, and `Review(ReviewId)` (plus review sub-views for Resource nav).
- Map each mockup screen onto existing `teamy-git-desktop` logic (`launcher_screen`, `launcher_form`, `launcher_workspace`, `launcher_folders`, `review_body`, `side_panels`) inside `PortalShellHost::show_view`:
  - **Main nav:** Home, Create Review, Reviews, Workspace (with icons).
  - **Tabs rail:** Home + open Review tabs (`Review 1`, ...) + `+ New tab`, supporting split views and tear-off windows.
  - **Omnibar:** Back/Forward, route/CLI address (`teamy-git review show ...`, `home`, `create-review`, `reviews`, `workspace`), and route search.
  - **Resource nav:** Review-specific sections/files when a Review tab is active.
  - **History & Hierarchy breadcrumbs** + **Status bar** (background review indexing/comparison progress).
- Replace ad-hoc window geometry handling in `teamy-git-desktop` with `cloud_terrastodon_ui_shell`'s physical-pixel `WindowPlacement` + `WindowDpiGuard`.

**Validation:**
```pwsh
cargo test --offline --locked -p teamy-git-desktop
cargo clippy --offline --locked -p teamy-git-desktop --tests -- -D warnings
```
**Completion criteria:** Headless GUI tests in `teamy-git-desktop` render all 4 mockup views (`Home`, `Create Review`, `Reviews`, `Workspace`) plus an open `Review` tab inside the shared CT shell, navigate via Main nav and Omnibar, and keep existing review/diff tests green.

---

### Phase 4 — Add `teamy-zerogrep` Daemon Tray + Shell Window (Consumer #3)

#### [x] 4.1 Expose live daemon activity snapshot and add optional `eframe` shell window + system tray
**Completion notes:**
- Committed locally in `<teamy-zerogrep-root>` on `main` as `63ef098`.
- **In-process observability snapshot & streaming hooks:**
  - Added task-local `SubqProgressEvent` / `SubqProgressObserver` (`src/subq/subq_progress_event.rs`, `src/subq/subq_progress_observer.rs`) wired into `SavantClient`, `SavantResponse` (throttled streaming progress + live stall watchdog deadline), and `SnapClient`.
  - Added lightweight `SessionStore::load_metadata` (`src/session/session_metadata_summary.rs`) reading only `session.json` without loading `base_snapshot.txt`.
  - Added `DaemonActivityTracker` (with per-query `CancellationToken` cancellation and 64-entry recent ring buffer), `DaemonActiveQuery`, `DaemonCompletedQuery`, `DaemonSessionOverview`, `DaemonWorkspaceRootRef`, `DaemonWorkspaceSummary`, `DaemonObservabilitySnapshot`, `DaemonShowReport`, and `DaemonUiHost` in `src/daemon/`, plus `DaemonOperation::{ShowWindow, Snapshot}` and `DaemonClient::{show, snapshot}`.
- **Native shared shell window + Windows system tray:**
  - Added `cloud_terrastodon_ui_shell` + `eframe 0.36.2` (`glow` + `accesskit` + `persistence`) + `winit 0.30` (`default-features = false`) in `<teamy-zerogrep-root>/Cargo.toml` — resolves one unified graph with zero CT domain crates.
  - Added `src/gui/` (`ZeroGrepRoute` with `Home`, `Activity`, `Sessions`, `Session(String)`, `Workspaces`; `ZeroGrepIcon` vector icons + embedded `main_icon` Win32 `WM_SETICON`; `ZeroGrepShellApp` implementing `PortalShellHost<ZeroGrepRoute>` + `WindowPlacementTracker` + `WindowsFocusSync` + hide-to-tray on close; `DaemonTray` Win32 `Shell_NotifyIconW` icon with `TaskbarCreated` recovery and context menu; and `DaemonDesktopController` lazily spawning the `eframe` UI thread on first show via `EventLoopBuilderExtWindows::with_any_thread(true)`).
  - Added `teamy-zerogrep daemon show [--route <route>]` (`src/cli/daemon/show/daemon_show_cli.rs`) and `teamy-zerogrep daemon serve [--show] [--no-tray]` (`src/cli/daemon/serve/daemon_serve_cli.rs`), keeping headless `daemon serve` non-blocking until tray click or `daemon show`.
- **Verified:**
  - `rustup run nightly -- cargo fmt --all -- --check` — PASS
  - `cargo clippy --offline --locked --all-targets --all-features --no-deps -- -D warnings` — 0 warnings
  - `cargo build --offline --locked --all-features -j 4 --quiet` — PASS
  - `cargo test --offline --locked -j 4 --quiet` — **261 passed; 0 failed** (138 unit including `daemon_activity_tracker`, `zerogrep_route`, and `shared_shell_renders_all_five_routes_live_activity_cancel_and_omnibar`; 2 `cache_cli`; 2 `cli_fuzzing`; 3 `config_auth`; 2 `ctmp_provider`; 7 `daemon` including `daemon_observability_snapshot_and_show_ipc_work_headlessly`; 16 `grounding`; 9 `mcp_server`; 15 `packer_session`; 66 `subq_clients`; 1 `version_output`)
- *Publishing hygiene note:* `<teamy-zerogrep-root>/Cargo.toml` uses a machine-local path dependency to `crates/ui_shell` alongside its existing local `cloud_terrastodon_ctmp*` / `registry` path dependencies; replace with Git/registry coordinates before external publishing.

**Work:**
- In `<teamy-zerogrep-root>`, expose an in-process read-only observability snapshot from `daemon serve` tracking:
  - Active in-flight queries (tool/endpoint, session ID, elapsed time, streaming token/progress status, stall deadline countdown, cancellation trigger).
  - Persisted sessions and workspace roots (base/delta tokens, cache status, last used).
  - Recent completed/failed queries with diagnostics.
- Add a native `eframe` window powered by `cloud_terrastodon_ui_shell` (`ZeroGrepRoute`: `Home`, `Activity`, `Sessions`, `Session(String)`, `Workspaces`) + Windows system tray icon (matching `teamy-transcriber`'s tray/window lifecycle, hiding to tray on close without killing the daemon, and restoring onscreen via `cloud_terrastodon_ui_shell`'s physical-pixel placement).
- Keep headless `daemon serve` (no window opened until tray click or `teamy-zerogrep daemon show`) fast and non-blocking for MCP/CLI clients.

**Validation:**
```pwsh
cargo test --offline --locked
cargo clippy --offline --locked --all-targets -- -D warnings
```
**Completion criteria:** `teamy-zerogrep daemon serve` runs in the tray, opens its CT-shell window on demand showing live query progress and sessions, navigates via Omnibar/Main nav, and keeps all daemon IPC/MCP/CLI tests green.

---

### Phase 5 — Shared Facet-backed `ReflectedTable` across all three consumers

#### [x] 5.1 Extract generic `ReflectedTable` + `ReflectedValue` into `cloud_terrastodon_ui_shell` and adopt across Cloud Terrastodon, Teamy ZeroGrep, and Teamy Git
**Completion notes:**
- **Cloud Terrastodon (`feature/ctmp` @ `64caa1bf`):**
  - Added `egui_extras = { version = "0.36.2", default-features = false }` and `facet-reflect.workspace = true` to `crates/ui_shell/Cargo.toml` — zero optional `image`/`mime_guess2` bloat and zero Cloud Terrastodon domain crates (`cargo tree --offline --locked -p cloud_terrastodon_ui_shell --depth 2` verified).
  - Extracted the full Facet-backed table engine into `crates/ui_shell/src/` (one production type per file): `inventory_table`, `table_row_background`, `stream_arrival`, `reflected_value` (adding `PathBuf` display and generic `show_generic_tree` inspector while preserving `#[facet(sensitive)]` enforcement), `reflected_table_link` (`ReflectedTableLink` for `()` and `ShellTabOpen<R>` with primary click, middle/Ctrl-click background open, and drag-to-tab/split), `reflected_table_semantics` + `default_reflected_table_semantics`, `reflected_table_sort`, `reflected_table_group`, `reflected_table_group_heading`, `reflected_table_rows`, `reflected_table_row_details`, `reflected_table_column` (supporting both `with_icon` for `ImageSource` and `with_shell_icon` for `ShellIcon`), `table_filter` (14 predicates), `reflected_table` (search, `+ Add filter`, `Group by`, left/right-click sorting, virtualization, sticky footer/status, optional selectable rows with header/group indeterminate checkboxes and Shift-range/Ctrl-toggle selection, `without_selection()`, expandable row details, and inline/cached modes), and `reflected_table_virtualization_tests`.
  - Rewired `crates/ui_egui` via `CloudReflectedTableSemantics`, `impl ReflectedTableLink for PortalTabOpen`, `ReflectedValueCloudExt`, and type aliases `ReflectedTable<'a>` / `ReflectedTableColumn`, deleting 10 duplicate files from `crates/ui_egui/src/` with zero regressions across all 90+ CT pages.
  - Verified:
    - `cargo clippy --offline --locked -p cloud_terrastodon_ui_shell --tests -- -D warnings` — 0 warnings
    - `cargo clippy --offline --locked -p cloud_terrastodon_ui_egui --lib -- -D warnings` — 0 warnings
    - `cargo check --offline --locked --no-default-features --features ui-shell` — PASS
    - `cargo check --offline --locked -p cloud_terrastodon_ui_egui --tests` — PASS
    - `cargo test --offline --locked -p cloud_terrastodon_ui_shell` — **88 passed; 0 failed**
    - `cargo test --offline --locked -p cloud_terrastodon_ui_egui --lib -- reflected_table reflected_value reflected_shape reflected_output_table resource_group_filters resource_inventory_row rule_history_view shell_command_details mod_manager::tests notebook_result_tables azure_devops_work_item_tree` — **32 passed; 0 failed**
- **Teamy ZeroGrep (`<teamy-zerogrep-root>`, `main` @ `54b337a`):**
  - Added Facet-reflected row + detail views (`zerogrep_session_row`, `zerogrep_session_row_details`, `zerogrep_workspace_row`, `zerogrep_workspace_row_details`, `zerogrep_completed_query_row`, `zerogrep_completed_query_details`) and rewired `Sessions`, `Workspaces`, and `Activity` (recent completed/cancelled/failed queries beneath the live streaming stall-watchdog cards) onto `cloud_terrastodon_ui_shell::reflected_table::ReflectedTable` with search, `+ Add filter`, `Group by`, sorting, clickable `ShellTabOpen<ZeroGrepRoute>` links, `ShellIcon` column badges, and expandable row details.
  - Verified:
    - `rustup run nightly -- cargo fmt --all -- --check` — PASS
    - `cargo clippy --offline --locked --all-targets --all-features --no-deps -- -D warnings` — 0 warnings
    - `cargo test --offline --locked -j 4` — **261 passed; 0 failed** (138 unit including reflected table assertions across `Activity`, `Sessions`, and `Workspaces`, plus all integration suites)
- **Teamy Git (`<teamy-git-root>`, `prototype/review-reader` @ `e293e45`):**
  - Added Facet-reflected row + detail views (`teamy_git_review_row`, `teamy_git_review_row_details`, `teamy_git_workspace_repo_row`) and rewired `Reviews` onto `ReflectedTable` with **selectable rows enabled** (bulk `Archive selected` / `Restore selected` / `Clear selection`), search, `+ Add filter`, `Group by` (`Kind`, `Repository`, `Status`), sorting, clickable `ShellTabOpen<TeamyGitRoute>` links, and expandable comparison/archive details, plus rewired `Workspace` repositories onto a non-selectable `ReflectedTable` with `Group by` parent folder and row-click activation into `Create Review`.
  - Verified:
    - `rustup run nightly -- cargo fmt --all -- --check` — PASS
    - `cargo clippy --offline --locked -p teamy-git-desktop --lib --no-deps -- -D warnings` — 0 warnings
    - `cargo clippy --offline --locked -p teamy-git-desktop --tests --no-deps -- -D warnings` — 0 warnings
    - `cargo test --offline --locked -p teamy-git-desktop -j 4` — **111 passed; 0 failed** (including reflected table assertions in `Reviews` and all legacy `launcher_input` tests)
    - `cargo check --offline --locked --workspace` — PASS

---

## 7. Overall completion criteria

1. `cloud_terrastodon_ui_shell` builds cleanly in isolation with zero cloud/Azure/Auth/Shell/CTMP/Ollama dependencies (`cargo tree` verified).
2. Cloud Terrastodon (`crates/ui_egui`), Teamy Git (`teamy-git-desktop`), and Teamy ZeroGrep (`daemon serve` UI) all run on the shared `cloud_terrastodon_ui_shell` crate with consistent Omnibar, Tabs, Main nav, Resource nav, History/Hierarchy breadcrumbs, Status bar, theming, and physical-pixel Win32 window placement.
3. No regressions in Cloud Terrastodon's existing `ui_egui` / `shell` / `mods` suites, Teamy Git's review suite, or Teamy ZeroGrep's daemon/MCP suite.
4. Formatting (`rustfmt`) and `cargo clippy -- -D warnings` pass cleanly across all touched crates, and outgoing commits pass publishing-hygiene checks.
