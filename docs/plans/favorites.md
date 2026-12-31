# Favorites as saved omnibar locations

**Status** — Both milestones implemented. See the milestone review records
for offline evidence and remaining desktop checks. The design discussion
below describes the baseline. For current commands and controls, see
[Favorites and the location bar](../cli-egui-parity.md#favorites-and-the-location-bar).

**Review decisions** — Reserve Ctrl+Shift+B for favorites in Cloud Terrastodon
only. Other shell hosts keep their current shortcut. Read older history by
defaulting missing DevOps scope to None and omit it when absent on write.
Carry forward the lessons of `57161a249`. Validate revisions under the writer
lock, retry only publication, reconcile state after successful writes and
surface failures. Exercise cold reopen, scoped privacy and stale completions.

**Baseline** — Cloud Terrastodon `ea27d7ef4` on `feature/ctmp`, 2026-12-31.

## Decision for the implementing agent

**Make the location bar work first.** A favorite remembers an address the
omnibar can already open. Pasting the address into a fresh tab, clicking its
favorite and choosing it from a notebook prompt must all reach the same native
page given the same account choice. Prove that equivalence before building
the star. Keep one resolver and two existing address formats.

| Save as | When to use it | Behavior on reopen |
| --- | --- | --- |
| **CLI** (default) | Return to this exact view and account. This is the canonical form of a resolved location. | Restore the saved account ID, authentication source and applicable tenant. If unavailable, ask for repair. |
| **Portal URL** (explicit choice) | Remember a supported HTTPS link without pinning credentials to one account. | Preserve the organization, project, resource and any tenant hint in the link. Resolve the account on each open, then produce the same scoped CLI location for navigation. |

Keep **ID** as a display and copy option. A bare ID lacks the context for
reliable navigation. Add no new URL scheme. Leave existing canvas-only links
alone. A favorite holds a validated location. It conveys no permission to
execute a shell expression and contains no cached response.

**Milestone 1** covers batches 1–4 and ends with a working Group access review.
**Milestone 2** covers batches 5–6 for organization, portability and bulk
navigation. Run the applicable release checks at both boundaries. Review the
first milestone separately before beginning the second.

## First end-to-end walkthrough

1. Paste `https://dev.azure.com/example/Platform/_workitems/edit/42` into
   the omnibar. Choose a matching account if needed. The native work item
   editor opens. Switch the address dropdown to **CLI**. Copy that scoped
   address into another tab and verify the same project, item and account.
2. Press **Ctrl+D**, leave **Save as CLI** selected, name it “Access request”
   and choose **Favorites bar → Reviews**, then **Done**. Click ★ and
   choose **Save another copy** to save a **Portal URL** in another folder.
   Changing the display dropdown never changes either copy.
3. Paste a resource group overview URL from `portal.azure.com`. Repeat the
   CLI round trip and verify the subscription, resource group and tenant.
4. Check two Entra groups and choose **Favorite selection**. Name it
   “Review groups” and place it in Reviews. Starring the inventory itself
   still opens the inventory.
5. Restart with the same profile. Open **Group access review** and run
   the two input cells.

   ```text
   solicit work-item as AzureDevOpsWorkItem
   solicit checked-groups as ShellEntraGroupSelection<EntraGroup>
   ```

6. In the second prompt choose **Favorites → Reviews → Review groups**.
   Check the two records and the indicated tenant. Choose **Store selection
   as variable and return**. The prompt preselects the temporary variable.
   **Submit** assigns `checked-groups`. Repeat for the work item with **Store
   as variable and return**. Either prompt can finish first.
7. Inspect `var show checked-groups` and run the nested owner/member
   projections against generated values. Their group keys, accounts and
   typed rows must survive capture. Repeat using the portable work item
   favorite under another eligible account. Verify which account was used.

The destination can roam. Captured values follow the existing
[notebook persistence policy](notebook-persistence.md). Saving or opening a
favorite never enables **Save variable** or **Save execution results**.

## Interaction contract

The Edge references guide placement, controls and behavior. Use the app's
current theme, icons, action visibility, focus handling and accessible labels.
The following defaults are proposed where the references leave a choice.

```text
←  →  ↻   [ current Cloud Terrastodon address                 ☆ ]  History
          [▸ Reviews]  [Groups]  [Access request]  …  [»]  [Other favorites]
```

| Gesture or surface | Behavior |
| --- | --- |
| **Ctrl+Shift+B** | Toggle the favorites bar across this profile's Cloud Terrastodon windows. Default visible. Remember the preference across restarts. Hiding the bar leaves the star, manager and notebook picker available. |
| **Ctrl+D** on an unsaved destination or click ☆ | Open **Add favorite** with the name selected and **CLI** preselected. Write once on Done and show ★ after success. Default to the last valid folder, initially **Favorites bar**. |
| **Ctrl+D** on a saved destination | Remove a unique match with **Undo**. If several entries match, show formats and folder paths and let the user choose one to remove. Ignore key repeats and pending writes. |
| Click ★ | Open **Edit favorite** for the matching entry, or choose among locations. Show **Remove** explicitly. Include folder paths in the tooltip. |
| Quick editor | Name, folder menu, **Save as** (CLI or Portal URL), **More**, **Done**, **Remove** for existing entries, close button. Show recent folders, both roots, a check beside the current folder and **Choose another folder**. Done or Enter commits edits. Escape or close discards the draft. A user choosing a portable URL never writes an intermediate account-pinned copy. |
| Full editor | **More** or **Choose another folder** carries the draft into a dialog with name, format picker, editable address, resolved scope preview, expandable folder tree, **New folder**, **Save**, **Cancel**. Validate before Save. Cancel returns to the unchanged quick draft or manager. |
| Bar | One row beneath the omnibar. Show ordered children of **Favorites bar** with local icons, labels and full tooltips. Folders open nested menus. Reserve trailing space for **Other favorites** and an overflow chevron containing just the hidden suffix in order. At minimum width expose both roots through one menu. |
| Open | Primary click uses normal current-tab policy. Middle click and modified clicks follow portal link conventions. Context actions offer new tab, split and new window. Drag to a pane uses the existing navigation preview. |
| Context menu | **Open**, **Edit**, **Cut**, **Copy**, **Paste**, **Delete**, **Add this page**, **Add folder**, **Show favorites bar**, **Manage favorites** as applicable. Right-clicking a folder targets that folder. Disable invalid actions with explanations. |
| Folder commands | **Open all (N)** in background tabs, a new window or a new named tab group. Count direct destination children in visible order. Skip subfolders. Confirm large batches, show skipped entries and respect unsaved-work guards. **Show tab groups** can expose existing live groups in a separate section without duplicating them in saved data. |

**Manage favorites** (milestone 2) is a normal portal page reachable from the bar, toolbar
menu and navigation even with no entries. On the left, search and a tree rooted
at **Favorites bar** and **Other favorites**. On the right, the current folder's
name, **Add favorite**, **Add folder**, an overflow menu and selectable rows
with icon, name, address, account hint and removal affordance. Search across
both roots by label, safe address and folder path. Show parent paths in matches
and restore the previous folder on clearing search. Never reorder stored items
while filtering. Use the shared reflected table for rows and virtualize long lists.

Support keyboard traversal, Enter to open, Escape to close one level and restore
focus, F2 to rename, Delete, multi-select, and keyboard alternatives for moving
items. Permit drag reorder or move only with an unambiguous destination. Cut
and copy use an internal clipboard scoped to this workspace. A cut takes effect
on successful paste. Only **Copy address** writes a link to the OS clipboard.
Confirm nonempty folder deletion with descendant counts. Undo restores IDs and
positions when still valid, otherwise report a conflict. Neither root can move,
be renamed or be deleted.

The manager's overflow menu includes **Sort by name** (explicit, stable, current
folder only), **Import**, **Export** and **Remove duplicates**. Preview all bulk
changes. Duplicate review groups equal destinations across folders, shows
locations and lets the user choose which copies to keep. Preserve deliberate
copies unless removal is confirmed.

**Scope.** Support recognized Cloud Terrastodon CLI locations and HTTPS
portal links that map to native pages. External sites, Edge HTML interchange,
private browsing, browser sync and OS protocol registration are outside this
release. Pinned tabs, history, Starting Points and favorites have independent
lifetimes. Closing a tab or clearing history cannot remove a favorite.

## Shared address contract

### One path from input to page

[`PortalAddress`](../../crates/ui_egui/src/portal_address.rs) currently renders
[CLI, Portal URL and ID](../../crates/ui_egui/src/portal_address_format.rs).
[`PortalOmnibox::submission`](../../crates/ui_egui/src/portal_omnibox.rs)
currently tries operation discovery and can fall back to a resource search.
Displaying a link today does not guarantee it can reopen the same page.

```text
Paste and Enter     Favorite click     Notebook Favorites picker
        └──────────────────┼──────────────────────┘
                  submit location + open intent
                            ↓
        parse allowed CLI arguments or supported HTTPS route
                            ↓
          resolve missing scope, project and account if needed
                            ↓
          canonical typed CLI location with explicit identity
                            ↓
          native tab + account seed + ordinary page loading
                            ↓
             optional user action to capture the loaded value
```

1. **Parse locally.** Put the shared navigation address contract and pure
   parser/formatter in `crates/shell/src`. Use existing typed Figue arguments,
   domain IDs and URL types. Keep egui types out of the shell. Map native
   routes to and from [`PortalTabTarget`](../../crates/ui_egui/src/portal_tab_target.rs)
   in `ui_egui`. Add each supported route once with its accepted fields,
   canonical formatter and optional HTTPS conversion. Reuse the same contract
   for address editing, CLI management, import validation and **Copy address**.
2. **Resolve only on explicit action.** Parse without a catalogue fetch,
   authentication or execution. Distinguish a complete location, a request
   for scope, an unsupported input and an invalid recognized address. After
   submission, bind any missing account and resolve a project name as needed.
   Keep pending state with the initiating tab generation and workspace. Reject
   stale completions after cancellation, navigation or a profile change.
3. **Navigate.** In [`portal_browser_toolbar.rs`](../../crates/ui_egui/src/portal_browser_toolbar.rs)
   carry the resolved scope with the target. The current target/search pair
   alone loses it. A favorite submits its chosen address to this same path
   with the intended tab disposition and optional prompt return action.
   Show the chosen representation in the receiving location bar when the
   navigation commits. A switch to CLI now shows the effective scope. Do not fake
   keypresses, overwrite an unrelated draft or toggle the user's display
   preference globally. Keep a pasted draft recoverable after an error or
   canceled leave confirmation. **Open in browser** remains a separate action.

### What the resolver accepts

- For ordinary Enter, keep `?` literal search and blank-search semantics.
  Recognize HTTPS and supported `ct …` navigation forms before generic
  [`OperationAddress`](../../crates/shell/src/operation_address.rs) discovery.
  Preserve explicit `>` commands, Studio pipelines and existing unrelated
  search/operation behavior. A malformed native address should explain the
  problem. Never turn a rejected URL into a search or retry a rejected
  navigation as a command.
- For favorites, pasted editor text, imports and `ct favorites add/edit`,
  accept only the closed navigation set below. There is no command, mod,
  browser or search fallback. Use the token parser and Figue to require one
  literal, read-only invocation with supported flags. Reject pipelines, command
  chains, substitutions, variables, stdin, mutation, watches and flags that
  change meaning without a native equivalent. Check syntax at token boundaries
  so quoted names round-trip. Never spawn a shell to parse or open an address.
  Reject unsaved documents, local paths, diagnostic and approval sessions,
  and generic operation pages without a reviewed native mapping.
- Validate scheme, exact host, port and path boundaries before resolving.
  Reject embedded credentials, token-bearing parameters, lookalike hosts,
  malformed escapes, unexpected fragments or query parameters and conflicting
  scope. Decode URL components once. Do not fetch a pasted URL or follow
  redirects. A supported link causes an ordinary authorized native page read.
- Leave the existing [canvas parser](../../crates/ui_egui/src/canvas/canvas_resource_link.rs)
  responsible for its existing card links. It may reuse the pure HTTPS
  recognizers for supported cards. Never send arbitrary imported drawing
  text through command discovery.

### Canonical CLI and HTTPS coverage

Render from the committed tab and its actual credentials, independent of
the visible format or an unsubmitted Studio draft. Reuse Figue `ToArgs`
and the escaping rules of `format_shell_command`. Keep friendly aliases in
labels. For supported locations the CLI dropdown, **Copy address** in CLI
mode and pinned favorites use the same canonical renderer. Pass the account
ID to `account_argument` without an alias. Use immutable account UUIDs, resolved
`--auth-source`, explicit bearer `--tenant`, and stable resource/project IDs.
Resolve an entered alias once before saving as CLI. A PAT address includes
`--account` and `--auth-source pat`, never a token or bearer tenant.
Avoid persisting `auto` or substituting defaults when a pinned account fails.

Illustrative equivalents after account and project selection follow. Braces
denote synthetic values. The resource group show command is proposed below.

```text
https://dev.azure.com/example/Platform/_workitems/edit/42
ct az devops work-item show 42 --org 'https://dev.azure.com/example' --project {project-id} --account {account-id} --auth-source browser --tenant {tenant-id}

https://portal.azure.com/#@{tenant-id}/resource/subscriptions/{subscription-id}/resourceGroups/Review%28East%29/overview
ct az resource-group show --resource-group '/subscriptions/{subscription-id}/resourceGroups/Review(East)' --account {account-id} --auth-source browser --tenant {tenant-id}
```

| Milestone 1 route | Address work and native result |
| --- | --- |
| DevOps work item | Parse `https://dev.azure.com/{org}/{project}/_workitems/edit/{id}`. Accept project UUID or encoded name. Preserve the full authority, virtual directory and collection for known HTTPS DevOps Server organizations. Use `AzureDevOpsOrganizationUrl` and the existing typed show command. The [REST work item URL](../../crates/azure_devops_types/src/azure_devops_work_item_url.rs) uses a different path. Open the native editor. |
| Azure resource group | Parse the portal fragment with or without `@tenant/`, including escaped ARM path segments. Validate `AzureResourceGroupId` and the overview blade. Add a real exact-ID `show` leaf under [resource-group](../../crates/azure_cli/src/resource_group/azure_resource_group_cli.rs), currently list/browse. Reuse `AzureResourceGroupListRequest` with exact typed matching initially. Do not assume the generic resource inventory contains groups. Open `PortalTabTarget::ResourceGroup`. |
| Single Entra group | Replace the current overview's search-by-ID address with [`ct az entra group show --group-id {id}`](../../crates/azure_cli/src/entra/group/azure_entra_group_show_cli.rs) and explicit bearer scope. Accept exactly one UUID for this route. Existing owner/member list addresses map to those sections. Never run the full group report to navigate. |
| Checked groups | Add a distinct typed `ct az entra group selection --group-id {id} …` read with repeated IDs and explicit bearer scope. Preserve a one-item selection as a selection. The existing show command also accepts multiple strings and stdin and returns richer reports. Keep its semantics intact. |
| Notebook | Use `ct notebook show --notebook {id}` for Editor. Fix the current positional rendering against [`NotebookShowArgs`](../../crates/shell/src/notebook_show_cli.rs). Provide a real typed view read for Variables, History and Permissions, for example `ct notebook view --notebook {id} --view history`. Return the relevant read-only summary with existing redaction. Never run cells, restore a revision or change trust. |
| Inventories | Support `ct notebook list`, `ct az entra group list` with explicit scope and `ct az devops org list`. Admit only forms that round-trip to their actual page. |

**Account selection for HTTPS.** A portal link binds no account. Respect the
tenant hint, subscription, organization, workspace and demo restrictions.
Use the active compatible selection or a single eligible match. Ask when
ambiguous. With no match, offer account setup or cancel. Resolve a tenant
domain only through known mappings or explicit selection. A tenant-less ARM
link needs a verified subscription/tenant association or a user choice. A
project name needs an exact match in the selected organization's scoped
project inventory. Use its ID for CLI. If lookup needs a read, show progress
and allow cancellation. No arbitrary server may receive credentials just
because its URL parses as a collection. Require an explicitly known server
and collection. Noninteractive CLI resolution reports the missing scope.

**Save and match.** Use the existing format labels. Default a new favorite
to CLI even when the bar displays a URL or ID. Show the actual address and a
short scope preview in both editors. Offer **Portal URL** only when the
supported link preserves the intended resource and view. Explain that the
account will be chosen on open. If CLI scope is incomplete, let the user
select it or explicitly save a supported portable link. Never silently convert
a section to overview. A pinned link with a missing account, source or
tenant offers **Repair account**, **Retry** and **Cancel**. A repair changes
the saved entry only after explicit confirmation. Disable the star with a reason when neither form works.

Persist one validated address per favorite as a Facet variant, either scoped
CLI fields or a typed portable HTTPS route. Derive the chosen address text
on demand. Do not persist executable source, a second competing target or a
transient account for portable links. Resolve a project name to its stable
ID when pinning CLI. Preserve an explicitly saved portable name as a name.
Make conversion between forms explicit in Edit. Copy and export use the saved
form. A later open cannot rewrite it.

Index by format and normalized route, including view and scope. Pinned matches
include the account and source. Portable matches use only the link's own
identity and tenant hint. Compare ordered group selections by deduplicated ID
set plus scope, retaining the saved order for display and capture. Ignore
titles, flag order and quoting. The star can match both a pinned and a portable
entry using the tab's known addresses and originating link. No lookup on paint.
Show both with format and folder labels before removal. Never deduplicate
across these two account policies. Allow intentional copies across folders.
Within a folder select an existing exact match or report a move conflict.

## Milestone 1 — Open a saved location and supply a notebook input

Each batch includes callers, focused tests and the relevant
[CLI and egui parity notes](../cli-egui-parity.md). Follow `AGENTS.md`,
including one production type per file. Use existing `ShellCheckbox`,
`ReflectedTable`, `format_timestamp` and `Button::shortcut_text` where
applicable. Show actionable failures at the point of interaction. Keep each
checkbox open until the listed checks exist and have passed.

### [x] 1. Make the omnibar bidirectional and scope-safe

Implement the address contract for the milestone 1 routes. Start with the
work item and resource group. Complete each parse → resolve → open → render
round trip in the omnibar before connecting the library.

- Convert the validated destination to [`PortalTabOpen`](../../crates/ui_egui/src/portal_tab_open.rs).
  Preserve ordinary history, preview tabs and work-item leave confirmation.
  Use `open_with` and a common scope-seeding path for current, background,
  split, group, window and drop. `DirectoryLink` currently seeds only some
  routes. Extend coverage for sections and DevOps, and validate before
  navigation so a rejected seed cannot leave a page using a previous account.
  Apply setup to the actual opened tab before the first load.
- Reuse [`PortalAzureContent`](../../crates/ui_egui/src/portal_azure_content.rs)
  and `azure_content_for_tab`. The [DevOps picker](../../crates/ui_egui/src/azure_devops_organization_picker.rs)
  already reads `content.authentication` and `content.devops_pat_accounts`
  through `ready_azure_devops_authentication_in`. Add explicit seeding for
  a resolved selection in the destination tab. Clear any conflicting PAT
  override for that organization when setting bearer auth. Never change
  another tab or let automatic organization seeding override a pinned choice.
  Invalidate stale account generations using the existing reset path.
- Compare target **and scope** before calling [`PortalTabs::open` or
  `open_kept`](../../crates/ui_shell/src/portal_tabs.rs).
  [`navigate_tab_now`](../../crates/ui_egui/src/app.rs) can configure the
  previous tab in place on target equality. Force a distinct tab if the
  same target is open with another selection. Protect unsaved drafts and
  retain both PAT and bearer identities across Back, Forward, duplication,
  split and drag. Extend [history metadata](../../crates/ui_egui/src/portal_history_entry.rs)
  where its bearer-only field loses scope. Preserve existing history reads.
  After a deferred leave confirmation, recheck the intended tab and scope.
- Make the group selection route self-contained. Carry the validated bearer
  selection and ordered nonempty group IDs in a new
  `PortalTabTarget::EntraGroupSelection` variant. Reject mixed scopes,
  deduplicate IDs preserving first occurrence, and keep unrelated inventory
  checkboxes unchanged. A pasted selection opens without a library. Editing
  or deleting a favorite never retargets a live review or breaks its history.

**Selection read contract.** Implement this with the selection route.
[`EntraGroupGetBatchRequest`](../../crates/azure/src/entra_group_get_batch_request.rs)
currently collects successful bodies into a single `Result`. Keep that
contract for existing consumers. Share its batch construction in `crates/azure`
with a read operation returning a per-ID outcome. Reuse the current
[`MicrosoftGraphBatchRequest`](../../crates/azure/src/microsoft_graph_batch_request.rs)
chunking and response-ID validation. Correlate by request ID and check each
returned group ID. Interpret each [entry](../../crates/azure/src/microsoft_graph_batch_response_entry.rs)
as found, missing (404), denied (403) or failed. Keep transport failures
distinct from missing groups. Preserve successful rows and saved order, with
an actionable summary for failures. Refuse capture until every ID matches.
Expose the same reviewed results through the selection CLI. Preserve cache
scope, explicit refresh, cancellation and separate error reporting. Retry
failed reads with invalidation so a cached failed subresponse cannot trap
the user in a retry loop.

**Verify before proceeding.** Run the same address fixtures through typed
rendering, literal submission and reopening. Assert the native page, account,
view and IDs. Cover aliases renamed after capture, PAT and bearer tabs for
the same item, a dirty editor, project names with spaces, encoded collections,
Unicode ARM components, tenant-less links, unknown accounts and conflicting
tenants. Prove invalid addresses and unsupported hosts produce an actionable error.
Reject credential-bearing URLs and executable expressions in the address
parser used by favorites. Test library activation again in batch 3.
Retain the existing ordinary omnibar and canvas regressions. Cover selection
review across a chunk boundary with reordered responses, a 403, a 404 and
a successful retry. Prove Back and Forward work without the original link.

### [x] 2. Persist validated addresses and expose the CLI

- Introduce `FavoritesLibrary`, `FavoriteId`, `FavoriteFolderId` and
  `FavoritesStore` alongside the shell contracts. Use generated typed IDs for
  entries and folders. Give the two roots stable keys independent of locale.
  Store a format version, monotonically increasing revision, ordered child
  references per folder, folder names and favorite records with name and
  address. Derive parent and location indexes on load. No second mutable ordering.
- Validate at every construction, import and write boundary. Require trimmed
  nonempty names, unique IDs, two intact roots, one parent per non-root,
  reachability, valid references and an acyclic tree. Reject moving a folder
  into its subtree. Copy allocates fresh IDs throughout. Move preserves IDs.
  Multi-item moves preserve order and ignore selected descendants of selected
  ancestors. Apply each logical operation atomically.
- Use Facet JSON under `roaming_data_directory()/favorites/library.json`
  and `favorites/demo/<account-id>/library.json` for demo. Respect
  `CLOUD_TERRASTODON_PROFILE` and inject roots in tests. Keep bar visibility
  and recent-folder preferences in UI storage, separately per workspace.
  Exclude all favorite data from cache cleanup, notebook journals, chat logs
  and history storage. Persist no `CliOutput`, cell text, tokens, approval,
  selected row snapshots or in-flight prompt state. Names and IDs may still
  be sensitive. Warn before exporting them.
- Show empty roots on first use. Create the library on first edit. Run I/O
  away from egui frames. Follow [`AgentApprovalStore`](../../crates/shell/src/agent_approval_store.rs)
  with one stable sibling lock per library. Use `lock_shared()` for reads
  and `lock()` for writes. Under the writer lock, re-read, check revision,
  validate once and publish via a same-directory `NamedTempFile`,
  `sync_all()` and atomic `persist()`. On Windows errors 5, 32 or 33,
  retry only the replacement with the returned file and bounded delays.
  Keep the last good snapshot on failure. Never silently overwrite corrupt
  or newer-format libraries.
- Share one app-owned snapshot across all windows and panes. Serialize edits
  and publish each revision once. Recheck external changes on focus and
  refresh. Retain drafts on revision conflict and offer reload. Drain admitted
  writes on exit and scope switch. Park the regular library, picker and return
  state together in [`PortalDemoWorkspace`](../../crates/ui_egui/src/portal_demo_workspace.rs).
  Invalidate outstanding return actions on switch, clear cross-scope clipboard
  and drafts, reject old callbacks by epoch and reload on return. Never revive
  a stale prompt just because its notebook reopened.

Keep the model independent of egui. Add Figue argument types under
`crates/shell/src`, starting with `favorites_cli.rs`. Wire `FavoritesArgs`
through [the entrypoint](../../crates/entrypoint/src/cli/command/mod.rs).
Use the same library operations from both front ends. These are proposed
commands, grouped by the batch that introduces them.

| Batch | CLI operations | Result |
| --- | --- | --- |
| 2 | `ct favorites list [--folder <id>] [--search <text>]`, `show <id>` | Ordered typed entries, paths, format, address, scope and revision. Support stable root selectors `bar` and `other`. |
| 2 | `add --name <name> --folder <id> --address <address>`, `edit <id>`, `move <id> --folder <id> [--before <id>]`, `remove <id>` | Validated change and resulting revision. Edit accepts name, folder, address or format. |
| 2 | `folder add`, `folder rename`, `folder move`, `folder remove` | Same tree invariants and nonempty-folder confirmation as egui. |
| 4 | `resolve <id> [--no-cache]` | Fetch an eligible selection or work item as typed output. Reject navigation-only targets with an explanation. |
| 5 | `copy`, `sort`, `duplicates`, `import`, `export` | Explicit source, destination and IDs. Preview destructive or bulk operations before applying. |

Use the shared parser for `--address`. Accept `--format cli` or
`--format portal-url` for explicit conversion. Use typed flags for account,
tenant and IDs. Show the proposed scope before changing account policy.
For a passed-in HTTPS address, keep the supplied form unless the user
requests conversion. Do not infer a pinned account in a headless process.
For a pinned entry, refuse conflicting scope overrides. For a portable
entry, apply a supplied compatible account only to this resolution.
Provide revision preconditions for scripted updates and require the reviewed
revision for destructive batch changes. Return structured
`CliOutput` values with ordinary JSON, Facet Pretty and text presentation.
Give user data inspection and management the standalone user gate used by
[`NotebookPersistenceArgs`](../../crates/shell/src/notebook_persistence_cli.rs).
Check origin before touching disk. Keep favorites private from agents and
nested execution, including window inspection and error output. Never grant
a capability merely because a link exists. The typed read in batch 4 uses
ordinary executor authorization. Register applicable operations and effects.
Opening tabs, managing focus and selecting a radio button remain UI interactions.

**Verify** with generated temporary libraries. Cover create, reopen, rename,
move, ordering, duplicate identity across accounts, cycle rejection, deletion,
interrupted replacement, unknown versions, two writers, denied agent access
and demo separation. Prove that a failed update preserves the previous bytes.

### [x] 3. Add the star, editors and favorites bar

- In [`draw_app.rs`](../../crates/ui_egui/src/draw_app.rs) the Cloud host's
  `show_omnibar` calls [`portal_browser_toolbar.rs`](../../crates/ui_egui/src/portal_browser_toolbar.rs).
  Add the star beside the address in that toolbar. Reserve its width before
  sizing the address and history controls. Register `toolbar.favorite` in
  `UiActionId`, descriptors, strings, appearance controls and `ct ui surface`
  handling. Keep the bar preference independent of the star's visibility.
- Capture the displayed tab's ID, generation, target, title and scope when
  editing starts. Use `portal_tabs_bar.rs` and `portal_history_ui.rs` for
  title and tab ownership patterns. A later tab switch cannot retarget an
  open draft. Scope widget IDs to window, pane, tab, surface and entry.
  Provide a fallback popup anchor when the toolbar or star is hidden.
- [`PortalShell`](../../crates/ui_shell/src/portal_shell.rs) already consumes
  **Ctrl+Shift+B** in `handle_sidebar_shortcuts`. Add a default-off host hook
  before sidebar handling in the focused window. In Cloud Terrastodon reserve
  that exact chord for favorites and move vertical tab collapse to
  **Ctrl+Alt+Shift+B**. Keep its pointer control, **Ctrl+B**, both resource
  shortcuts and other hosts' bindings intact. Handle each physical press once
  with exact modifiers. F10 temporarily hides the bar with its toolbar without
  changing the stored preference.
- Respect `shortcuts_enabled`, modal and editor focus. A focused canvas owns
  **Ctrl+D** for duplicate when it has a selection. Preserve text editor
  shortcuts and prevent default fallthrough when a dialog consumes a key.
  Handle shortcuts once per focused viewport, never once per rendered split.
  Update shortcut hints and keyboard help.
- Implement the quick and full editors, folder creation, removal and undo.
  While saving, disable repeated mutation, keep input on failure and show
  retry. Materialize only the committed target, including when Studio has
  unsent text. Never save a partial address.
- Default to CLI on add. **Save another copy** in the edit popup permits a
  different folder or representation. Changing format previews the exact
  address and scope implications before commit. Preserve the old entry if
  conversion fails. Only offer commands available in the current milestone.
- Place the bar inside the Cloud toolbar panel below its address row. Follow
  the current per-window or per-pane toolbar layout. Use measured widths and
  test overflow at the exact fit boundary, including DPI and long Unicode
  labels. Keep the open menu anchored by ID during a resize. Supply an empty
  state with **Add this page** and **Add folder**.
- Submit saved locations through batch 1. Show the initiating account when
  choosing among ambiguous scopes. If an entry changed during deferred
  navigation, cancel the pending open and ask the user to choose again.
  Only attach prompt state after the destination actually opens.
- Add **Favorite selection** next to **Store selection as variable** in
  [`entra_directory_ui.rs`](../../crates/ui_egui/src/entra_directory_ui.rs).
  Share the checked-row extraction and account. Disable saving an empty or
  incomplete selection.
- Expose **Add to favorites** on supported tab and resource-link context menus.
  Capture the clicked destination, even on an inactive tab. Use
  `PortalNavigationDrag` for opening drops. Separate favorite reordering from
  workspace drops and commit only on the intended release.

**Verify** with egui input frames for both toolbar modes, split focus, hidden
chrome, two viewports, modifier/repeat cases, popup cancellation, tab switching,
undo, write errors, canvas duplicate and existing sidebar behavior in a host
without favorites. Check accessible star state in both themes.
Check a work item, resource group, Entra group, selection and notebook survive
restart and reopen in the right scope. Repeat with two tenants, identical
labels, another account active, a missing account, a deleted notebook, an
unsaved work item and a canceled drop. Check that opening a favorite records
one ordinary visit and that rendering the collection makes zero service calls.
Compare activation with a direct paste. Include the stored format, address
copy, conversion, duplicate matching and original tab draft in the assertions.

### [x] 4. Complete the notebook round trip

[The existing input panel](../../crates/ui_egui/src/notebook_cell/notebook_input.rs)
already lists compatible variables, accepts drops, offers Browse and owns a
one-shot submission channel. Preserve all four behaviors. Add **Favorites…**
beside Browse and offer the same folder tree and search even with the bar
hidden. Show eligible entries first and explain disabled choices. Determine
eligibility from the declared target kind and requested shape without fetching.
Preserve Browse for the shapes it already supports.

| Prompt | Eligible favorite | Capture |
| --- | --- | --- |
| `AzureDevOpsWorkItem` | Work item | Use the saved record shown by `portal_azure_devops_work_item.rs`. Include the revision and custom fields. An unsaved draft stays local. |
| `ShellEntraGroupSelection<EntraGroup>` | Group, group section or checked-group selection | Use `ShellEntraGroupSelection::new` with the exact authentication selection and loaded group records. |
| Other shapes | None initially | Preserve existing variables and drop behavior. Add adapters only with real typed captures and tests. |

**Read and review.** Keep the [work item worker](../../crates/ui_egui/src/workers/azure_devops_work_item.rs)
and its dirty-editor guard. For `ct favorites resolve`, use the existing
[`AzureDevOpsWorkItemShowArgs`](../../crates/azure_devops_cli/src/work_item/show/azure_devops_work_item_show_cli.rs)
dependency in [the shell](../../crates/shell/Cargo.toml). Build its typed
authentication arguments from the resolved UUID and source, including
tenant only for bearer. Supply the organization and project ID, full expansion,
no historical timestamp and no field filter. Verify the resulting selection
matches the chosen scope. Both paths use `AzureDevOpsWorkItemGetRequest`.
No direct DevOps SDK dependency is needed in the shell.

For groups use the selection read from batch 1 or the loaded single
`EntraGroupGetRequest` result. Only a complete review can become a typed
`ShellEntraGroupSelection`. Construct it in the shell or GUI, preserving the
account and ordered records. Keep shell-specific types out of `azure_cli`.
Show progress, retry and cancel. Use normal cache behavior and explicit
invalidation for refresh. Use the executor's bounded cancellation scope and
check ownership after awaits. Store the record the user reviewed without
issuing a second read. Show the resolved account before capture, especially
when the selected favorite was saved as a portable link.

**Return to the right cell.** Treat a picker launch as a temporary relationship
between one live prompt and one destination tab.

1. Record the source workspace generation, notebook ID, cell UUID, unique
   prompt instance, expected shape, originating tab and destination identity.
   Keep the sender in `NotebookInput`. Launch a separate foreground tab or
   split so the editor and its running task remain intact. Attach the return
   action only after navigation succeeds. A normal bar click stays independent.
2. In that destination show the requested name, notebook and expected type,
   **Store as variable and return**, and **Back without storing**. Outside a
   prompt retain ordinary **Store as variable**. Provide the same return
   behavior for Browse followed by a bar click in the linked tab when the
   new target is compatible and the user explicitly chooses to use it.
3. Extract the shared capture step from
   [`NotebookRegistry::show_store_variable`](../../crates/ui_egui/src/notebook_registry.rs).
   The current fallback can use the active notebook, first notebook or a new
   Scratchpad. A prompt capture must address the originating open workspace
   directly. Recheck that the prompt is still waiting and the reviewed
   scope and target are unchanged. Call `SolicitCommand::accepts` before
   storing. Preserve the original `CliOutput`, provenance and sharing limits.
   Do not serialize through JSON or infer types from display names.
4. Use `ShellVariables::store` once for a fresh temporary name. Extend its
   allocator to skip names reserved by outstanding prompts so a request for
   `temp1` cannot be assigned before Submit. Return to the editor, reveal
   the cell by UUID, preselect that name and focus
   **Submit**. Leave a visible link to Variables. If the original tab closed,
   offer to reopen the same notebook only when the same prompt is still
   alive. Never redirect a late completion into a different notebook.
5. **Submit** rechecks compatibility through `NotebookInput::submit`. If
   the preselected binding was removed, renamed or replaced, clear the
   selection and require a fresh choice even for a same-type replacement.
   Track the selected binding's generation individually. Using only the
   workspace-wide `bindings_revision()` would invalidate one selection when
   another prompt stores an unrelated value. Keep the existing
   `solicit` → `variable set` review and publication in
   `cloud_terrastodon_shell_expression.rs`. The temporary variable remains
   available. Only normal successful assignment and explicit notebook
   policy can persist the named value. Canceling after Store leaves the
   explicitly captured temporary value but does not assign the prompt name.

Handle concurrent prompts independently, including two of the same type.
Do not use a global “last prompt”. On rerun, cancel, deletion, account or demo
switch, unrelated tab navigation or prompt replacement, invalidate the return
action and drop stale completions before any variable write. Closing a picker or a
review tab alone leaves the prompt waiting. Preserve `poll_notebook_runs` and
`NotebookRunAll` scheduling. Keep human-only solicitation checks, approval,
disclosure and demo restrictions. The demo group summary type cannot satisfy
a full-record prompt. Work item storage remains disabled in demo mode.
Give disabled picker entries the specific reason, such as “Demo mode only
provides group summaries” or “Work item capture is unavailable in demo mode”.

**Verify** the opening scenario and extend
`group_access_notebook_compares_saved_work_item_and_group_snapshots` in
[`notebook_cell.rs`](../../crates/ui_egui/src/notebook_cell.rs). Include two
notebooks waiting simultaneously, reversed completion, stale cancellation,
a missing group, wrong shape, wrong tenant, rename/removal before submission,
double-click Store, a prompt called `temp1`, pre-existing bindings, hidden
provenance, an agent caller and restart with persistence off and on.
Assert actual Facet shapes and scope through `var show` and nested `map`.
Exercise the real submission path in tests.

**Milestone 1 exit.** Demonstrate both example URLs and their canonical CLI
forms by direct paste and favorite activation. Complete the two-prompt
walkthrough with fresh and reopened profiles. Record the milestone 1
verification results below. Keep manager, import and bulk actions out of
this review.

### Milestone 1 review record

The first isolated review passed 62 tests across Azure (1), shell (13),
egui (46) and the shared UI shell (2). It exercised typed URL and CLI
navigation under two accounts, history with a dirty work item, stale links,
selection outcomes, prompt submission and nested group mappings. The CLI
test also reopened the file after committing and rejected a stale writer.
`./check-all.ps1` passed after formatting and Clippy fixes. No live account,
browser or production profile was used. Keep desktop visual checks and
a fresh-process walkthrough separate from this headless review.

## Milestone 2 — Organize and share saved locations

### [x] 5. Finish the manager, folders and portability

Add `PortalPage::Favorites` and update its enumeration, title, icons, routing
in `draw_app.rs`, navigation key in `portal_navigation.rs`, page margins and
address in `portal_address.rs`. Generate the copyable list command from the
typed CLI schema. Use pane-local folder, expansion, search, scroll, selection
and draft state. Keep the shared library owner on `MyApp`. No selection
or draft should jump to another entry when sorting or reloading.

Implement the manager and context menus described above. Reuse the full editor
from batch 3 and mutations from batch 2. Build previews from the same operations
used for commit. In particular, show how an import will remap IDs, distinguish
intentional cross-folder copies and identify account references that need
attention. Keep folders intact when removing duplicate links. Deleting a
favorite never deletes its target, a captured variable or a notebook.

Export a versioned native file for the chosen subtree or entire collection.
On import, validate every stored address through the same allowlist, allocate
fresh IDs, check references and cycles, and review the proposed merge before
one revision-checked commit. Ask before mapping unresolved pinned accounts.
Portable entries stay unpinned. Never open entries or call services on import.
Use iterative traversal and responsive progress for large trees without
arbitrary item or depth limits.

**Verify** tree and search navigation, keyboard-only CRUD, moving selected
folders and descendants, canceled drag and paste conflicts. Round-trip a
generated export into an empty and populated profile. Reject invalid addresses,
cycles, inconsistent scope and stale confirmations without partial writes.
Inspect serialized output for synthetic secret and payload sentinels.

### [x] 6. Add bulk navigation and expand route coverage

Use the existing tab, window and group operations in
[`PortalTabs`](../../crates/ui_shell/src/portal_tabs.rs) and
`portal_tab_action.rs`. Preflight a snapshot of direct children before
opening. Report unavailable entries and ask before opening the valid subset.
For more than ten destinations show the count and account breakdown before
proceeding. Create one new window or one named group only if at least one
destination can open. Keep order and preserve the existing foreground tab
for background opens. Dispatch through the same scoped navigation logic
as a single favorite. Bound work across frames and allow canceling remaining
opens. Never close tabs that already opened on a later failure.

Expand support to further ARM views, Entra blades, DevOps projects and chat
views one family at a time. For each, add typed capture,
canonical address round-trip, explicit account handling, icon, title, CLI
representation and unavailable-target tests together. Record support in the
parity guide. Require a reviewed typed adapter before offering a new destination
as a notebook input. A new portal route must make an explicit decision about
whether it can be saved.

**Verify** group and window creation, mixed accounts, canceled leave prompts,
partial failures, folder counts, no accidental notebook execution and no
cross-window duplicate input handling. Check that the optional live tab-group
section follows renames and disappears when the group closes.

### Milestone 2 review record

`./check-all.ps1` passed, including the workspace, examples, tests,
formatting and Clippy checks. Cargo reported existing unused dependencies
in `azure_types`, `hcl_types` and `zombies`. The focused run below passed
**123 tests** across Azure (2), pathing (1), shell (17), egui (62) and
the shared UI shell (41).

| Area | Offline evidence |
| --- | --- |
| Addresses | Direct paste and saved links reached the same work item and resource group under two accounts. A cached project name now requires the same unique match as a fresh lookup. Scope and view round trips covered bearer and PAT selections, older history without a PAT field and a dirty work item. |
| Editors and organization | Input frames exercised the star, quick and full forms, two windows, cancellation, nested folders, overflow, filtering, keyboard reordering, bulk approval, canceled opens and missing notebooks. A window now closes only its own submitted draft. Reviewed imports retained the tree and intentional copies. |
| Notebook return | Real egui clicks covered Favorites with a hidden bar and Browse followed by a work item link. The tests checked group completeness, an account change in the source tab, a dirty work item, explicit Submit, temporary binding identity and reverse-order responses. The group access example exercised typed nested projections. |
| Durability and privacy | Tests covered independent writers, a blocked Windows replacement, a roamed library without a lock, a stale UI edit followed by reload, retry and undo, invalid trees, private data access, demo separation and discarded callbacks. The scale test used 10,000 entries and deep folders. |
| Fresh processes | The built executable created a folder, added a portable work item, a scoped two-group selection and a notebook location, previewed sorting and export, then imported into a second isolated profile. A new process verified remapped IDs and unchanged addresses. All three command spellings worked. |
| CLI changes | Separate invocations copied an entry, removed the chosen duplicate and converted a PAT-scoped work item to a portable link. A stale edit and an attempted pipeline were rejected without changing the library revision. |

Reviewed rendered egui frames with synthetic data in light and dark themes,
including narrow views and 175% scaling. These checks caught a competing
folder popup ID and a full editor constrained to the quick editor's height.
Both were fixed. The headless checks do not establish native screen-reader
output, OS window focus across monitors, or live Azure and DevOps behavior.
Those remain manual checks. No production profiles or services were used.

## Release checks for each milestone

Use generated IDs, typed fixtures, `tempfile::tempdir()` and an isolated
`CLOUD_TERRASTODON_PROFILE`. Keep Cargo on the configured workspace target.
Inspect tests before running them. Cargo offline mode alone cannot stop a test
from reading credentials or contacting services. Use the existing anonymous
executor, temporary work cache and egui frame harnesses. No production
profiles, browser files, accounts or network access are needed.

Run these checks from the worktree root in an isolated PowerShell session.
Review any new tests matching the filters before running them.

```powershell
$env:CARGO_NET_OFFLINE = 'true'
$env:CLOUD_TERRASTODON_PROFILE = Join-Path $PWD 'target/isolated-favorites-tests'
$env:TEMP = Join-Path $PWD 'target/favorites-temp'
$env:TMP = $env:TEMP
New-Item -ItemType Directory -Force -Path $env:TEMP | Out-Null
cargo test --offline -p cloud_terrastodon_shell -p cloud_terrastodon_ui_egui `
  -p cloud_terrastodon_ui_shell -p cloud_terrastodon_azure -p cloud_terrastodon_pathing `
  --lib --config profile.test.debug=0 --message-format short -- `
  favorites_ favorite_native_addresses portal_history::tests `
  portal_browser_toolbar::tests portal_omnibox::tests portal_address::tests `
  sidebar_shortcuts_toggle_tabs_and_resource_nav_horizontal_and_vertical `
  group_access_notebook_compares_saved_work_item_and_group_snapshots `
  run_shortcuts_are_consumed_once_by_the_focused_notebook_pane `
  portal_workspace::tests canvas_resource_link::tests `
  custom_portal_nav_drag_retains navigation_context_menu_offers_split `
  directory_drag_reorders_inside mapped_groups_expand_the_member_table `
  every_resource_navigation_and_full_bleed selection_outcomes_survive `
  navigation_address::tests `
  command_round_trips_the_inventory_authentication_selection portal_tabs::tests `
  shell_variables::tests `
  batch_identity_is_independent_of_input_order_and_duplicates `
  duplicate_resource_group_views_can_change_accounts_independently `
  shell_keeps_the_earliest_saved_chat_or_notebook_position_including_mods `
  reflected_table::tests history_evicts_oldest_visits_at_capacity `
  notebook_persistence_and_chat_are_outside_cleanup_targets
./check-all.ps1
```

Treat each successful round trip as an equality check on typed data.
Formatting and parsing a pinned location must preserve its exact route and
scope. For each portable location, resolve it under two eligible accounts.
The resource stays fixed, the effective CLI changes and the saved link
stays byte-for-byte unchanged. Exercise the reverse conversion only for
views that have a lossless portal representation.

Confirm each filter ran the intended tests. Record actual counts, failures,
fixes and remaining manual checks here. Exercise a fresh process as well as
reopening in the same session.

| Release check | Evidence required |
| --- | --- |
| Address round trip | Compare direct paste, favorite activation and prompt navigation by typed route, view and resolved credentials. Rename an account alias, change the active account and prove pinned and portable links follow their own policies. |
| Edge-inspired UI | Light and dark captures of star, quick and full editors, nested folder menus, overflow and input picker, adding the manager in milestone 2 using synthetic labels. Check narrow split, high DPI, keyboard focus and screen-reader labels. |
| End-to-end notebook | Run the opening scenario in both prompt orders. Reopen with a different active notebook. Verify exact IDs, account, work item revision, types and correct destination workspace. |
| Safety | Demonstrate no execution on add, list, import or hover. Test stale callbacks after cancel and demo switch. Verify no agent reads or writes, no credentials in exports and no mutation of the underlying resource. |
| Durability | Restart immediately after an acknowledged save. Race a CLI edit with a GUI draft. Verify recovery after a failed write, deletion, cache cleanup and resetting history. |
| Scale (milestone 2) | Exercise a generated library of 10,000 entries, deep folders and long labels. Check that hidden items remain reachable, search is responsive, frame rendering does no disk or service I/O and no egui ID collisions occur. |

Update [the group access walkthrough](../cli-egui-parity.md#review-group-access-against-a-work-item)
with the Favorites path and plain Browse fallback. Document the new shortcuts,
storage locations, target support, CLI examples, account repair, import format
and the difference between removing a link and clearing a saved value.
Close this plan only when the checks above have recorded outcomes.
