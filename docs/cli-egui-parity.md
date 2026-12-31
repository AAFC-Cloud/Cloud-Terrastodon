# CLI and egui parity

Every egui data page and domain action needs a discoverable Cloud Terrastodon
CLI equivalent. Add both entry points together, backed by the same request
objects and domain workflows. Review account selection, tenant and service
scope, server-side filters, refresh behavior, and write verification when
checking parity.

The CLI can return structured data that egui displays in several sections.
The address bar should offer the equivalent typed command for a reproducible
page. The GUI retains its own tabs, splits, focus, local table state, and
notifications. Logs and background work are scoped to the running application.

## Favorites and the location bar

**Ctrl+D** adds the current location. Press it again to remove a unique match,
or click the filled star to edit the saved name, folder or address. When several
copies match, choose one by format and path. **Ctrl+Shift+B** shows or hides
the bar across Cloud Terrastodon windows. Vertical tabs use **Ctrl+Alt+Shift+B**
here. Other hosts of the shared shell keep their own shortcuts.

A **CLI** favorite records the effective account UUID, authentication source
and tenant where applicable. A DevOps PAT selection records an account ID,
never a token. **Portal URL** keeps the HTTPS resource identity and any tenant
hint. It chooses an eligible account on each open. A project name resolves to
an exact project ID before opening the native work item. A Server collection
must already be tracked. Changing the address dropdown leaves saved entries
alone. Paste a supported location into the omnibar to open the same page.

| Destination | Copyable command |
| --- | --- |
| DevOps work item | `ct az devops work-item show <id> --org <org> --project <uuid> …` |
| ARM resource group overview | `ct az resource-group show --resource-group <arm-id> …` |
| Entra group, members or owners | `ct az entra group show --group-id <id> …`, `ct az entra group member list --group-id <id> …` or `ct az entra group owner list --group-id <id> …` |
| Checked groups | `ct az entra group selection --group-id <id> --group-id <id> …` |
| Notebook editor and related views | `ct notebook show --notebook <id>` and `ct notebook view --notebook <id> --view variables`, `history` or `permissions` |
| Inventories | `ct az devops org list`, `ct az entra group list …`, `ct notebook list` |
| Favorites manager | `ct favorites list` |
| ARM inventories | `ct az subscription list …`, `ct az resource list …`, `ct az resource-group list …`, `ct az storage account list …` |
| Storage account | `ct az storage account show --storage-account <arm-id> …` |
| Entra group sections | `ct az entra group role-assignments --group-id <id> …` and the corresponding `azure-role-assignments` and `audit-log` commands |
| Entra users | `ct az entra user list …`, `show <id> …` and `show <id> --deep …`. For `owned-groups`, `owned-applications`, `application-assignments` and `azure-role-assignments`, specify `--user-id <id>`. |
| DevOps projects | `ct az devops project list --org <org> …` and `ct az devops project show <uuid> --org <org> …` |
| Project inventories | Use `ct az devops` with `repo list`, `project group list`, `project team list`, `service-endpoint list`, `agent pool entitlement list`, `build definition list --include-latest-builds` or `test plan list`. Each takes `--org <org> --project <uuid> …`. |
| Chat inventory and views | `ct agent chat list`, `ct agent chat show <chat-id>`, `ct agent chat draft list <chat-id>`, `ct agent chat transcript <chat-id>` and `ct agent chat limits show <chat-id>` |

The ellipsis stands for explicit authentication flags. For example, use
`--account <uuid> --auth-source browser --tenant <uuid>` for a bearer account
or `--account <uuid> --auth-source pat` for a DevOps PAT. The URL alternative
covers work item edit links and Azure portal resource group overview links.
A bare ID is useful for copying but cannot identify the account and page.

At a notebook `solicit` input, choose **Favorites** and review the saved
work item revision or the complete group selection. **Store as variable and
return** creates a temporary typed variable in the waiting notebook. The
prompt remains open until **Submit**. An unsaved edit, a partial group result,
or an unrelated notebook cannot replace the reviewed value. Existing notebook
save policies continue to govern persistence. On the CLI, use
`ct favorites resolve <favorite-id>` for those typed reads. Supply an account
when resolving a portable link. Add `--no-cache` to refresh the read.

Favorites are private to the interactive user and standalone CLI. The app
stores them under roaming application data in `favorites/library.json` and
`favorites/demo/<account-id>/library.json`. The file contains names and
validated destinations. It excludes credentials, downloaded records and
notebook results. A name, URL or ID can still be sensitive. Deleting a link
leaves the resource, captured variables and saved notebook results intact.

### Organize and share favorites

Open **Manage favorites** from the toolbar context menu, the navigation list
or the bar. Search covers both roots. Clearing the search returns to the
previous folder. Drag a handle to a folder or before another handle. Drag
the name of a saved location to open it in a pane. Use **Ctrl+X**, **Ctrl+C**
and **Ctrl+V** for the internal clipboard, **Ctrl+Up/Down** for reordering,
**F2** to rename and **Delete** to remove. **Copy address** writes the saved
representation to the system clipboard. **Undo** restores the prior library
when no other writer has changed it. If a CLI edit races with an open draft,
choose **Reload favorites**, check the current entry, then choose **Use the
current revision** before saving the draft.

**Open all** considers only the folder's direct links. It can open background
tabs, one new window or one named tab group. Review any unavailable links or
batches larger than ten before proceeding. Canceling leaves opened tabs intact.
**Show tab groups** lists live groups separately from the saved folders.

Use `ct favorites` (aliases `favourites` and `bookmarks`) from a standalone CLI.
Both roots have stable selectors, `bar` and `other`. Use the IDs from `list`
for other folders and entries.

```powershell
ct favorites folder add --folder bar --name Reviews
ct favorites add --folder bar --name "Access request" --address "https://dev.azure.com/example/Platform/_workitems/edit/42"
ct favorites list --search "Access request"
ct favorites export --file .\reviews.json --folder bar
```

The last command previews an export. To write a new file, repeat the command
with `--confirm --revision <preview-revision>`. Review copies, sorting, imports,
nonempty folder deletion and changes of account policy the same way.
Use `duplicates` to review matches and repeated `--remove <id>` to pick copies
to remove. At least one copy of each location must remain. Import validates a
native export, assigns fresh IDs and retains the saved account choices.
Open a pinned entry once with **Repair account**, or save a replacement in
**More → Change account**. Changing a CLI address to `--format portal-url`
requires a supported HTTPS representation. Converting a portable entry with
`--format cli` requires an explicit account.

## Shell and notebook integration

Reuse the existing typed CLI leaf and its `invoke` implementation when exposing
an operation in the shell. Accept the identity of the resource the leaf operates
on. Compose related lookups in the shell, such as parsing a work item URL with
`from string as AzureDevOpsWorkItemUrl`, selecting `org_id`, and passing that
organization to `org show`.

The shared `CliCommand` trait lives in `app`. The entrypoint supplies its Figue
schema to the shell. Azure DevOps organization list and show bind the leaf
selected by that schema to the same implementation as the CLI. `azdo org list`
and `az dev-ops org list` resolve to the same rule target. An embedded shell
mounts the linked command families into its Figue schema. Row blocks use the
same mounted schemas for argument binding.

Azure, Azure DevOps, and Source contribute their command-family mounts to the registry. Each
mount refers to the family's independently registered Thing. Figue composes
those mounts with the host's globals and host commands. The composed schema
drives parsing, help, and completions. Terminal and shell dispatch bind the
selected typed arguments through the same leaf registration. Registered leaves
can supply terminal behavior such as stdin input or live progress. Terminal
commands without a leaf registration run through their family's dispatcher.
Shared leaves use `register_cli_leaf!` to attach their CLI adapter to the
registered Thing. The same contract carries explicit approval metadata for
leaves exposed to the shell.

Pass typed `CliOutput` through the pipeline. Use Facet shapes for structured help,
field projections, preflight validation, and rich presentation. Use borrowed
projections for fields and rows when their source already owns the value. Apply
format hints at presentation and keep schema-only inspection offline when the
output shape is known.

Commands can register a pipeline planner alongside their reflected arguments.
The planner validates known input shapes and determines whether the command
needs a runtime value. An effect-free inspection can replace the preceding
stages with a metadata result. `shape show` does this even when followed by another
command, which receives the shape report as its input. `shape` defaults to `shape show`.
If the planner cannot determine the input shape, `shape show` reports an error
before any command runs.
Approval uses the rewritten pipeline, so skipped stages need neither identity
resolution nor approval for their effects.

Register each admitted shell leaf's `Operation` and `ActionSubspace` (or legacy
effect metadata for leaves awaiting cutover) alongside its declarative
`ShellCommandContextRequirement` contract. `CloudTerrastodonShellContext`
governs command visibility and admission across terminal, notebook, Agent Chat,
and the isolated rule-evaluation subshell (`request`, `permit`, `deny`, `if`,
`;`, and pure transforms).

Agent approval canonicalizes arguments locally through `ArgumentCanonicalizer`
contracts before default resolution or execution, producing both a structural
`CanonicalOperationArguments` value (where aliases and GUIDs compare equal) and
`PresentedOperationArguments` (per-argument alias/GUID dropdown choices).
Shipped `built-in:` `ct` shell rules (`built-in:azure-explicit-identity` and
`built-in:azure-devops-explicit-identity`) require explicit account and tenant
selectors for Azure bearer auth, or an explicit account plus tenant or PAT
selection for Azure DevOps. Both rules use `count | is >= 1` so a command
with multiple matching authentication arguments still receives the check.

### Reading and writing rules

The rule input `$request` is an `OperationAuthorizationDecisionRequest`.
Its `canonical_arguments` field wraps a dynamic Facet value. Read an argument
with `$request.canonical_arguments.value.auth_source`. Exact permits compare
the entire canonical wrapper. The editor checks declared fields, receiver types
and function names in every branch. Keys inside the dynamic value depend on the
command and are resolved when the rule runs.

```text
if { $request.origin | is ExecutionOrigin::Agent } {
    if { $request.canonical_arguments.value.auth_source | is not pat } {
        require-review
    }
} else {
    if { $request.read_only() | is true } { permit }
}
```

The `else` clause is optional. Older saved rules with adjacent branch blocks
still run and display with `else`. An empty block does nothing.
Origin comparisons accept `ExecutionOrigin::Agent` and `ExecutionOrigin::User`.
On the authentication source, `pat` means `AuthSource::PersonalAccessToken`.
The editor checks enum names before saving, including in unselected branches.
Use `is unset` for an absent or null argument. Use `is --missing` for an absent
field and `is null` for an explicit null. `is --present` includes null fields.

### Calling registered functions

`$request.read_only()`, `$request | call read_only` and
`variable show request | call read_only` use the same pipeline stages.
A field such as `$request.origin` uses `select`. Parentheses identify a
function that borrows the preceding value and takes no other arguments.
Use `call "registry endpoint"` for labels containing spaces. Calls work on
typed workspace variables and selected fields too.

The shell resolves the name against the input type. It accepts only
unambiguous, pure shared-reference registrations. The planner reads the
declared return type for `| shape` without invoking the function. A call
preserves the input's disclosure restrictions.

A resolved `call` has one child operation in the action tree. Its name pairs
the receiver's qualified type with the registered label, for example
`cloud_terrastodon_registry::transitive_action_subspace_snapshot::TransitiveActionSubspaceSnapshot::read_only`.
Use `$request.subspace_snapshot.children[0].operation` on a resolved call to
match that method in a rule. Preflight, permission reviews and rule history
show which method was selected. The child describes the work covered by the
stage's approval. Execution and disclosure still have independent decisions.

If the receiver type depends on a live value, preflight marks the call as
deferred. The shell resolves the method before asking for permission and
checks the reviewed identity again before invoking it. Chat keeps a paused
receiver in memory so approval can resume without replaying earlier stages.
After closing that session, run the pipeline again to obtain a fresh receiver.

Fixed commands in a row block follow the same type checks as a top-level
pipeline. For a typed collection of container registries, the following
expression checks the method on each registry and `id` on the returned
endpoint. It describes the keyed map without reading the collection or
calling the method.

```text
$registries | map { $_ | call "registry endpoint" | select id } | shape
```

Use `$_.action.read_only()` for a method on a field of the current row.
Numbered references such as `$1.action.read_only()` use the same syntax.
Each named field and each side of `&&` is checked independently. A dynamic
argument can postpone method resolution until a row is bound. If the output
type remains unknown, `shape` reports that it cannot determine the type.
Filtering or reordering a typed collection keeps the selected items available
to methods. For example, `$registries | limit 3 | select { $_ | call "registry endpoint" | select id }`
returns the first three IDs. The selection shares its original in-memory
collection while it remains in use. Command-bearing row blocks still require
a human shell session.

In a rule, `$request.effective_caller().chat_id()` looks up the authenticated
caller's chat, if any. `$chat_access_granted` belongs to the current rule
evaluation. Saved rules using `$request.arguments`, `$request.read_only`
or the previous selector spellings remain readable.

### Shell navigation

**Shell** opens **Chats**. Its sidebar also lists **Notebooks**, **Examples**,
**Models**, **Rules & Profiles**, **System prompt**, **Commands**, **Registry**
and **Mods**. **Add mod** opens its own page from the Mods inventory.
After reviewing a build, **Copy command** includes the reviewed digest and
your storage choice. A change to the executable invalidates that command.
Adding a build leaves permission and activation as separate actions.
Use **Group by · Family** on Commands to browse a command family. Click its
heading to collapse the group or an individual command's arrow to read its help.

In an open chat or notebook, select **Profile** to inspect the rules that
apply to it. A notebook with separate profiles has **Human** and **Agent**
links. **All chats** and **All notebooks** return to the corresponding
inventory and the shared Shell sidebar. The window navigation command accepts
`ct agent window navigate shell` and the individual page names documented in
`ct agent window navigate --help`.

Drag a page link or navigation button to a pane edge to open a new tab in
a split with both navigation rails collapsed. The original tab stays open.
Drop in the center of an existing split pane to add a tab to that pane.
For example, drag **Open Request Type in Registry View** to the right edge
to inspect the schema alongside an unsaved rule. Middle-click or Ctrl-click
opens the type in a background tab.

### Inspecting types and references

Open **Registry** to search the linked build. **Types** includes the nested
types reachable from registrations. **Things** lists explicitly registered
values and their registered collection forms. **Operations** shows requests,
results and declared effects. **Functions** includes constructors, projections
and conversions. Loading these tables reads schemas without running the commands.

Check **Hide wrapper types** on **Types** or **Things** to hide containers such
as `Vec<T>`, `Arc<T>` and `Option<T>`. Maps and `Result<T, E>` stay visible.
The filter leaves field links and **Used by** references intact.

In a rule, use **$request shape** to browse fields and copy a registered
function call. **Open Request Type in Registry View** opens the full definition.
Middle-click to keep editing in the foreground. Select a field name to follow
its payload through wrappers such as `Option`, or follow the declared type to
inspect the wrapper itself.

On a type page, **Functions** shows registrations that accept the type as input.
The **Callable** column identifies functions available through `call`. Follow an
output type to find methods you can chain. **Traits and contracts** lists
explicitly registered trait implementations and capabilities. For example,
`From<T>` appears on the type it produces. **Used by** links back to fields and
signatures that refer to this type.

The same metadata is available from the terminal. Use a qualified name from
the Types table when two types share the same short name.

```text
ct registry type list
ct registry type list --hide-wrappers
ct registry type list --things-only
ct registry type show OperationAuthorizationDecisionRequest
ct registry operation list
ct registry icon list
ct registry entry list
ct registry entry list --callable --filter read_only
```

### Managing saved chats and notebooks

**Chats** and **Notebooks** open in descending order of **Last activity**.
Both timestamps come from saved events. Click **Created** to sort by the
first event. Search, group, or filter the table and check the items to remove.
**Delete selected** shows each title, ID, and reviewed revision, including
checked items outside the current filter. **Delete permanently** removes the
selected journals and their revision histories. Independent forks and
authorization records remain. Previously archived chats appear in the list.

The corresponding terminal commands require the current revision shown by
`ct agent chat list` or `ct notebook list`.

```text
ct agent chat delete <chat-id> --revision <number> --confirm
ct notebook delete <notebook-id> --revision <number> --confirm
```

A later edit blocks deletion of that item. Stop active work and refresh the
list before reviewing it again. When a batch partly succeeds, the remaining
items stay visible with the errors from their individual deletions.

### Rule profiles

Open **Rules & Profiles** to create a profile or fork an existing one. Open a
profile to review its rules, see which notebooks use it or create a notebook
pinned to it. Select a rule ID to inspect the full definition and any previous
revision still in force. New proposals start inactive. Choose **Enable** to
activate a proposal or **Delete** to remove it. An enabled rule offers
**Disable**. When an update is pending, **Apply update** replaces the live
revision. To revoke the live revision and leave the proposal disabled, open
the rule and choose **Disable rule** under the previous revision.
Mandatory rules stay enabled in every profile.

New notebooks and chats follow the active workspace profile. Pin a named
profile from the notebook editor, Permissions or the chat composer. Choose
**Manage profiles** to browse all profiles. Switching a chat profile affects
future tool calls and pending decisions. It leaves earlier messages intact.
A fork starts with the profile of its source revision. Use `built-in:active`
to resume following the workspace selection.

Every human and agent command in a notebook and every chat tool call needs
permission. A missing decision defaults to **Ask**. Sharing a result or error
with a model needs a separate decision. Execution grants never authorize
disclosure. Select **Both** to use one rule for both decisions. A denial at
one step does not imply a denial at the other. Direct human terminal commands
remain available for profile management. Old per-command gates, read-only mode
and temporary read presets no longer grant access.

For example, create a profile and inspect the editable template for human reads.

```powershell
ct safety profile create local
ct safety rule template human-reads
ct safety rule template permit-account --tenant sample --account personal
ct safety rule template deny-account --tenant sample --account restricted
ct safety profile create analysis --from local
ct safety profile use local
```

**Add shell rule** offers the same templates. The account templates match
the specified agent account and tenant together. The permit template allows
only pure operations and reads. Other identities receive no decision from that
rule. Use canonical IDs when a rule must be independent of alias changes.
The human template uses `$request.read_only()` to check the whole operation
including its declared children. A missing effect tree, a write or a request
for user input fails that check. The account templates use
`$request.account_selectors()` and `$request.tenant_selectors()` to include
verified aliases when available.

**Save rule proposal** puts a revision in **Awaiting review**. Open it from
the profile and choose **Enable** to make a new rule active. An existing rule
keeps its last enabled revision until you apply the proposed update or disable
the active revision. **Overview** and **Rule history** in the resource
navigation follow the specific profile or rule.

### Reviewing a request

In a notebook or chat, select **Request** or **Response draft** under the
review form to inspect the typed values. Select **Rules** to see the current
profile evaluated against this request. **Would match** identifies an
inactive revision. A proposed human-read permit, for example, can match
`help` while the default decision remains **Ask**. Open the rule from the
warning, review it and enable it, then retry the command to evaluate it again.

Middle-click **Open request** to open another tab or drag it into a split.
For a live Agent Chat request, **Review and submit** edits the same draft
as the conversation. Submit applies to the entire pending call, including
all stages. Historical checks and notebook request snapshots are read-only.
**Response draft** shows the proposed decision. Its operation and argument
preview leaves the scope, use limits and lifetime in the typed grant.

An approval creates a scoped permit in the decision log. **One call** covers
one invocation. **This cell** and **This notebook** restrict future reuse to
the selected scope, principal and argument conditions. The choice to include
agents is explicit. In notebook **Permissions**, select **Saved grants** to
find revocable permits, including their cell IDs and argument constraints.
The **Grant** action there permits any arguments for the specified command and
principal in that notebook. The remaining profile rows preview commands
without their arguments. A live check also considers actual arguments, any
required confirmation, applicable denials and resource rights.

### Updating saved commands

In saved cells and custom prompts, change `| test` to `| safety test`,
`auth preflight` to `safety preflight`, `agent rule` to `safety rule` and
`agent profile` to `safety profile`. The built-in approval rule upgrades
automatically. Review any custom rule that matches a renamed command by its
operation identifier. Use `safety rule test` to check which execution rules
match the new name.

### Rule history

Select **History** in the browser controls. The resource navigation provides
**App history**, **Tab history** and **Authorization requests**. The request
list covers notebooks and chats across the workspace. **This tab** selects
checks initiated in this tab in the current window. Open the timestamp for an
individual request. The request's **Rules** page separates recorded
contributions from a preview of the current profile. Previews ignore saved
grants, evaluate each revision independently and never change permissions.

The Shell's **Rule history** link opens the same list. From a profile or a
rule, **Rule history** limits the list to that profile or to checks where
the rule contributed. Equivalent commands include `ct safety history`,
`ct safety history --profile restricted --rule human-reads` and
`ct safety history --check <id>`.

Search by command, rule ID or type name. Click a command for its argument
definition. Expand a row to see which rules contributed, follow argument
types such as `AzureAuthenticationArgs` to the Registry, or reopen the
originating notebook or chat. Rule links open the current definition.
Types from an unavailable build retain their recorded names.

Each row describes a live policy check. **Ask** means the check required
review. A later approval can produce a separate **Permit** for the same
attempt. Execution and disclosure are separate. A permit alone says nothing
about whether a command finished or a model received its result. Repeated
identical checks on the same attempt appear once. Hypothetical stages inside
`safety preflight` and `safety test` do not generate attempts.

A window keeps up to 500 recent check snapshots in memory. Values and drafts
are unavailable for protected inputs. Older or reopened checks show saved
metadata and recorded rule matches. An inactive rule's hypothetical match
is a current preview and never appears as a recorded contribution.

Saved history retains type and command names, effects,
identifiers, decisions and times. It excludes command arguments, rule source,
tool output, messages and reviewer notes. Deleting a journal leaves this
independent history intact. The view returns up to 500 recent checks from
a rotating 2 MiB file. Rotation leaves saved grants and denials unchanged.
History covers multiple chats. An agent needs an explicit `permit --chat-access`
for the history command, just as it does for the chat inventory.

### Testing a profile in a notebook

Use `help | safety test --explain` to include the match for every rule
revision. Each item in `rules` identifies the revision, its state, its target
and its isolated verdict. A missing verdict means evaluation was unavailable.
An `abstain` verdict means the expression made no decision. The normal
`execute` and `disclose` verdicts still use only enabled rules.

Pipe a command into `safety test` to evaluate its rule decisions without preparing
or executing the preceding stages. The shell evaluates the supplied selectors
literally without resolving accounts, loading credentials or consuming grants
for the commands under test. The test command and any subsequent stages run
under the caller's actual permissions. Use the same aliases or IDs as the rule
when testing offline. The simulation never changes the selected profile.

```text
run-as agent { az rg list | safety test --execute deny --disclose abstain }
run-as agent { az rg list --tenant sample --account restricted | safety test --profile analysis }
```

Each stage reports `execute` and `disclose` as `permit`, `deny`, `ask` or
`abstain`. The corresponding `effective_execute` and `effective_disclose`
fields substitute `ask` for `abstain`. Optional expectations check each
stage's raw verdict. Omitting `--profile` tests the current selection.
Save cells in a notebook to rerun them with **Run all**.

In a terminal, use `ct safety test --profile analysis 'run-as agent { echo hi }'`
to test a quoted expression. Use a single quoted target or a pipeline into
`safety test`. The shell rejects a command that combines both forms.
`ct test list` and `ct test run` are for registered runtime verification cases.

If the profile has a **Both** denial for the pair above, the following cell
checks both decisions and reports a custom failure message.

```text
run-as agent { az rg list --tenant sample --account restricted | safety test } |
    map { $_.execute | is deny && $_.disclose | is deny } |
    assert "Agent access to the restricted account must be denied"
```

### Reviewing commands

In Agent Chat, **Permit** and **Deny** default to **One call**. **Submit**
applies the displayed choice. To block an agent from using a specific tenant,
choose **Deny**, **Save denial rule**, select only `tenant`, choose **All commands**,
and submit. Leave **This command** selected to limit the rule to that operation.
The rule applies to chats using that profile. Every argument in a group
must match its reviewed canonical value. Missing fields do not match.
Choose **+ OR group** and check `account` to block either the tenant or
the account. Set **Saved rule message** for future matches.
Hidden inputs disable rule creation. The reason and continuation apply to the
current call. Manage saved rules in **Rules & Profiles**.

Human reviewers can save the same rule for the first pipeline stage with
`ct review respond <CHAT_ID> <CALL_ID> --revision <REV> --decision deny --save-deny-stage 1 --match-argument tenant --all-commands`.
Repeat `--match-argument` to require additional matches in the first group.
Add `--or-match-argument account` for an alternative. Each alternative
accepts a comma-separated list of required fields. The CLI uses `--reason`
for both the current denial and the saved message.

For results, choose **Only this result** or save a disclosure rule.
Use `--save-disclosure-rule operation-results --disclosure-arguments exact`
to match the complete argument record, or replace `exact` with field names
such as `account,tenant`. Argument matching requires one resolved request.
Both saved denials and disclosure rules accept `--rule-until` with a UTC
timestamp. The editor converts a selected duration to a fixed expiry when
you select it. An expired rule abstains, leaving other rules and grants
in effect.

Execution denials have a separate `PolicyDenied` outcome. A generic notice
withholds the reason. Sharing the message includes the denial reason.
Use `--save-disclosure-rule policy-denials` to remember that choice.
**Include full rule source for this reply only** (`--include-denial-rule`)
requires explicit human approval and the same enabled rule revision.
It can disclose literal arguments from the policy. A changed or unavailable
revision cannot supply source.

Execution runs through an async, monotonically stackable
`OperationAuthorizationPolicy` chain combining `CommandProfilePolicy`,
`ShellRuleEngine`, the append-only `OperationAuthorizationDecisionLog`
(NDJSON-backed for durable `Thread`, `Notebook`, `Cell`, and `Global` scopes;
memory-only for one-call `Attempt`, `CellRun`, and `ToolCall` scopes), and
`ReadOnlyAuthorizationPolicy` during automatic previews. Both Agent Chat and Notebook
reviews use the unified `ReviewResponseDraftEditor`, showing the crawled
transitive `ActionSubspace` tree, per-argument alias/GUID dropdowns, scope
(`One call`, `This cell`, `This notebook`, `This chat`), optional ISO-8601 grant
timespan (blank for no expiry), optional execution timeout, optional call-count
limit (unchecked for unlimited uses on scoped permits), selected-argument
matching, prior grant history, subspace drift notices, and (for Agent Chat tool
calls) output disclosure (`Share automatically`, `Review output first`, `Keep
hidden`) plus optional deferred or post-run future-call promotion via
`DurableToolCallCard`. Active permits can be inspected and revoked from the
thread composer or Notebook Permissions view. Deny rules and forced review take
precedence, and tool invocation and result sharing retain separate gates.

The organization list, resource-group list, project list and show, work-item
show, and build-folder prune leaves declare `Operation` subspaces and child
dependencies. `azdo work-item show` binds its work item ID, organization,
project, and resolved authentication to the child read. Project list and show
bind the organization and resolved authentication to the project inventory read.
Team and group list bind the organization, project selector, and resolved
authentication; group list declares `ById` and `ByName` subspaces so name
resolution includes the project inventory read. An ordinary prune selects the
`Prune` subspace (`[Read, Write]`), while `--dry-run` selects the read-only
`DryRun` subspace. Every nested `executor.execute(child)` call verifies its
effects and subspace against the active parent permit's snapshotted
`TransitiveActionSubspaceSnapshot` before authentication, cache invalidation, or
execution, and fails closed if an operation's declared subspace has drifted
since a permit was granted.

`azdo org show` accepts an organization argument or one typed
`AzureDevOpsOrganizationUrl` from the pipeline. For example, use
`from string as AzureDevOpsWorkItemUrl | select org_id | azdo org show` after
producing a work-item URL string. Agent Chat reviews the preceding stages, then
binds and reviews the concrete organization before looking up its registration.

### Slice text and limit rows

Use `substring` for a single string and `chars` for a list of characters.
Both count Unicode scalar values, so a combining mark counts separately.
Offsets start at zero. Omitting `--length` takes the rest of the string.
Reading past the end returns only the available text.

```powershell
ct shell 'echo "A🌱B" | substring --start 1 --length 1'
ct shell 'echo "A🌱B" | chars | limit 2'
ct shell 'help list --short | limit 100 | as json'
```

`limit` and its aliases `top`, `first`, `take` and `head` accept positive row
counts and default to one. The agent's sharing budget applies independently.
Use `lines | limit 100` for the first 100 trimmed, nonempty lines of text.
The pipeline stage `as json` changes the display format and preserves the input type.

## Recent additions

Commands below use the same account and service scope as the matching desktop
operation. Add the relevant authentication and scope flags when selecting a
specific account, tenant, organization, project, or Helix server.

| Desktop operation | CLI equivalent |
| --- | --- |
| Account list, details, registration, rename, or removal | `ct account list`, `show`, `add`, `rename`, or `remove` |
| Account sign-in, replacement, and device code | `ct account login azure` with `--reauthenticate` or `--device-code` where applicable, `ct account login helix` with optional `--server` and `--reauthenticate`, `ct account login azure-devops` with a piped PAT, and `ct account login gitea` |
| Account sign-out | `ct account logout profile <account>`, `ct account logout helix <account> --server <name>`, and `ct account logout all` |
| Account credentials, sessions, and scoped defaults | `ct account credential`, `ct account session list`, `ct account session show helix`, and `ct account default`. Set or clear a Helix server's account default through `ct account default helix set` or `clear`. |
| Tracked Azure tenants, aliases, discovery, and directory details | `ct az tenant list`, `add`, `forget`, `alias`, `discover`, and `show` |
| Default Azure tenant | `ct az tenant show-default` to read and `ct az tenant default <tenant>` to set |
| Resource groups and resources in a subscription's Overview | `ct az resource-group list` and `ct az resource list`. The desktop filters the tenant-wide results by subscription ID. |
| Entra users, My User, and user search | `ct az entra user list`, `show`, `me`, and `search` |
| Entra user directory attributes | `ct az entra user show <object-id-or-UPN> --deep` reads an expanded Microsoft Graph property set, including sign-in identities and mail aliases. |
| Entra user profile photo | `ct az entra user photo --file <path> [--user-id <user-id>]`. Omit the ID for the signed-in user. |
| User group memberships and ownerships | `ct az entra group list --for-member <user-id>` and `ct az entra user owned-groups --user-id <user-id>` |
| User application ownership and assignments | `ct az entra user owned-applications --user-id <user-id>` and `application-assignments --user-id <user-id>` |
| Application assignment role and permission details | `ct az entra service-principal app-role-catalogue`, `app-role-assignment list`, and `delegated-grants`. [Grant and revoke application permissions](#service-principal-application-permissions) from the CLI. |
| User Azure role assignments | `ct az entra user azure-role-assignments --user-id <user-id>` |
| Entra groups, properties, search, members, owners, and directory audit | `ct az entra group list`, `show`, `search`, `member list`, `owners`, and `audit-log` |
| Entra group directory and Azure role assignments | `ct az entra group role-assignments --group-id <group-id>` for directory roles and `ct az entra group azure-role-assignments --group-id <group-id>` for Azure RBAC |
| Direct Entra group access and exact user address lookup | `ct az ad group list`, `group member list --group-id <id>`, `group owner list --group-id <id>`, and `user lookup-address --address <address>` also run inside the shell. Add `--report` to keep unresolved and ambiguous results as data. |
| Entra application registration list, search, details, authentication settings, and credential expiry data | `ct az entra application-registration list`, `search`, and `show` |
| App registration API permissions, owners, and Azure role assignments | `ct az entra application-registration api-permissions`, `owners`, and `azure-role-assignments`, each with `--application-object-id <object-id>` |
| Permission catalogue for an API's enterprise application | `ct az entra service-principal api-permission-catalogue --service-principal-id <object-id>`. Configured permission display names are matched to the API's declared delegated scopes and app roles. |
| Azure DevOps permissions for an Entra user, group, or app registration | `ct az devops entra-permissions --user <user-id>`, `--group <group-id>`, or `--application <object-id>`. The scan uses the selected tenant's tracked organizations. Repeat `--org` to narrow it. |
| Tracked Azure DevOps organizations and tenant associations | `ct az devops org list`, `show`, `add`, and `remove` |
| Azure DevOps organization users and license changes | `ct az devops license-entitlement user list`, `show`, and `update` |
| Azure DevOps project list, overview, and work items | `ct az devops project list`, `project show`, and `work-item recent` |
| Azure DevOps team backlog levels, backlog items, and ancestor context | `ct az devops work-item backlog list`, `work-item backlog items`, and `work-item ancestors` |
| Azure DevOps work item details, form, and editing | `ct az devops work-item show <id> --org <org> --project <project> --expand all`, `ct az devops work-item type form <type> --org <org> --project <project>`, and `ct az devops work-item update <id> --org <org> --project <project> --patch <file> --if-rev <revision>`. Set and clear individual custom fields through `work-item field set` and `work-item field remove`. |
| Azure DevOps project repos, groups, teams, service connections, agent pools, pipelines, and test plans | `ct az devops repo list`, `group list`, `team list`, `service-endpoint list`, `agent pool entitlement list`, `build definition list`, and `test plan list` |
| Pipeline last run, run history, and settings | `ct az devops build definition list --include-latest-builds`, `ct az devops build list --definition <id>`, and `ct az devops build definition show <id>` with the matching `--org` and `--project` |
| Pipeline run details, stages, jobs, tasks, and logs | `ct az devops build show <run-id>`, `ct az devops build timeline <run-id> [--timeline-id <id>]`, and `ct az devops build log <run-id> --log-id <id>` with the matching `--org` and `--project`. Use a log ID from the timeline. |
| Pipeline security, YAML, and variables | `ct az devops build definition security <id>`, `yaml <id> [--branch <name>]`, and `variables <id>` with the matching `--org` and `--project`. Branches use `ct az devops repo branch list --org <org> --repo-id <repository-id>`. |
| Tracked Helix servers, defaults, and Innovation Suite URL | `ct helix server list`, `show`, `add`, `remove`, `default`, and `set-innovation-suite-url` |
| Helix work orders and exact-ID lookup | `ct helix work-order list` and `ct helix work-order show <work-order-id>` |
| Helix Shared Ticket Console and ticket details | `ct helix ticket list` and `ct helix ticket show <record-id>` |
| [Excalidraw Overview and Folders](native-canvas.md#find-and-exchange-drawings) | `ct excalidraw list`, `new`, `import`, `rename`, `copy`, `folders`, `add-folder`, `remove-folder` and `discover`. Discovery starts with no roots. |
| [Excalidraw Editor](native-canvas.md#semantic-actions) | `ct excalidraw show <id>`, `edit <id> --actions <json>`, `find`, `shortcuts`, `icons`, `icon`, `image`, `images`, `copy-style`, `copy-elements` and `paste-elements`. Editing actions include selection, view changes and inert tab references. |
| [Excalidraw History and Export](native-canvas.md#revisions-and-copies) | `ct excalidraw history <id>`, `undo <id>`, `redo <id>`, `restore <id> <revision>` and `export <id> <path> [--revision <revision>]`. Exports require a new path. |
| Agent Chat model inventory and metadata, local conversation, and server startup | `ct ollama model list`, `ct ollama model show <model>`, `ct ollama run <model>`, and `ct ollama server start` |
| Agent Chat thread titles and system prompt template | `ct agent chat rename <chat-id> <title>` for an open thread, `ct agent prompt show`, `ct agent prompt set <prompt>` for future threads, and `ct agent prompt template` for the built-in version |
| Rules & Profiles | `ct safety profile list`, `show <id>`, `create <id> [--from <source>]` and `use <id>` |
| Notebook and chat profile selection | `ct notebook create <title> --profile <id>`, `ct notebook profile <book> --profile <id>`, `ct agent chat create --model <model> --profile <id>` and `ct agent chat permissions <chat> --profile <id>` |
| Rule history in all notebooks and chats | `ct safety history [--profile <id>] [--rule <id>] [--check <id>]` |
| Rule detail and revision review | `ct safety rule list`, `show <id>`, `add --target both --expression <rule>` and `review <id> --revision <revision> --decision <enable\|keep-disabled\|delete>` each accept `--profile <id>`. |
| Rule templates and tests | `ct safety rule template human-reads`, `ct safety rule test [--profile <id>] -- <command>` and the shell pipeline `<command> \| safety test [--profile <id>] [--explain]` |
| Execution plan | `ct safety preflight '<expression>'` previews the current execution policy, resources and deferred checks. |
| Models, global tool result limits | `ct ollama approvals settings [--max-result-tokens <n>] [--unknown-context-tokens <n>]` |
| Registry types, Things and references | `ct registry type list [--things-only] [--hide-wrappers]` and `ct registry type show <name>` |
| Registry operations and functions | `ct registry operation list` and `ct registry entry list` |
| Registry icons | `ct registry icon list` |
| Mods and individual builds | `ct mod list`, `ct mod inspect <key>` and `ct mod add <executable> [--in-place] [--digest <sha256>]` |
| Commands and expanded help | `ct shell "help list --short"` and `ct shell "help <command> --text"` |
| Read-only shell notebook code cell | `ct shell '<expression>'`. Supply explicit group IDs on the CLI in place of a GUI session variable. |

Use `--no-cache` on the cached Entra and Azure DevOps inventory reads for fresh
data. Entra group and application registration searches use display-name tokens.
Entra user search supports the desktop's exact lookup through
`--exact-display-name`. Helix ticket listing and details include assigned and
unassigned open tickets in your support groups by default. Use
`--assignee unassigned` or `--assignee assigned` to narrow the results and
`--limit` to search more records.

For Azure DevOps organization and project data, copy the desktop command to
reproduce its selected credential. Pass `--tenant <tenant>` to use the tenant's
default Entra account, as the desktop does when opening an associated
organization. The CLI also supports the organization's configured PAT default.
Use `--has-license` to require a fresh entitlement check before a license change.

Photo export writes to a new file at the requested path. Structured output
contains the saved path or `null` when the user has no photo.

## Service principal application permissions

Use `app-role-assignment list` in place of the former `app-role-assignments` command.
The plural `app-role-assignments` is an alias for the group and accepts all three subcommands.
The client receives the permission. The resource exposes it. Use the **service
principal object ID** for each in the selected tenant.

```powershell
ct az entra service-principal app-role-assignment list --service-principal-id <client-object-id> --no-cache
ct az entra service-principal app-role-catalogue --service-principal-id <resource-object-id> --no-cache
```

For example, to grant `Application.ReadWrite.OwnedBy`, look up the Microsoft Graph
service principal in the tenant. In its catalogue, find the enabled role with
that value and `Application` in `allowedMemberTypes`. Use the role's `id` for
`--app-role-id`. The following command grants the permission immediately.

```powershell
ct az entra service-principal app-role-assignment add --service-principal-id <client-object-id> --resource-id <resource-object-id> --app-role-id <role-id>
```

To revoke a grant, match the client, resource, and role in the assignment list.
Use the assignment's own `id` from `list` or `add` for `--assignment-id`.

```powershell
ct az entra service-principal app-role-assignment remove --service-principal-id <client-object-id> --assignment-id <assignment-id>
```

Both writes invalidate the client's cached list. [Microsoft Graph may take time
to replicate changes](https://learn.microsoft.com/graph/api/serviceprincipal-list-approleassignments?view=graph-rest-1.0)
even when you repeat `list --no-cache`.

## Compare work item expectations with Entra groups

In Entra Groups, check the groups and choose **Store selection as variable**.
The variable holds the selected rows and their account for the current window.
**Variables** opens with the saved selection in view. For manual examples, rename
the variable to `checked-groups` to use the examples below. Use the same Entra
tenant for the address lookups and group reads. A work item field should contain
one email address or UPN per line.

Use `var show checked-groups | map group_ids` to see the selected IDs. Append
`| as json` or `| as facet` to a cell to preview and copy that representation.
For details on a known ID, use `az ad group show --group-id <id> | as facet`.

`$checked-groups | map groups | top 2` shows the first two saved rows in the
group table. Use `$first = $checked-groups.groups[0]` to save the first group
and display its overview. `map groups[0]` also selects that group from the
preceding record. An assignment stores the result of the entire
expression on its right. `$a = 4` and `var set a 4` both store the number 4.
Use a semicolon between statements, even on separate lines. For example,
`$a = 5; $b = "321"` assigns both variables. A pipeline, quoted value or
array can span several lines.

Use `run-as agent { ... }` in a notebook or `ct shell` to execute a pipeline with
agent permissions. For example, `run-as agent { az rg list --tenant badone --account supersecret }`
checks the selected tenant and account against saved agent rules. **This is a real
run.** If permitted, the command executes. To preview the pipeline without
running the target, use
`safety preflight 'run-as agent { az rg list --tenant badone --account supersecret }'`.

The block receives the incoming pipeline value and returns its last result. Every statement inside the braces runs with agent permissions. An agent keeps its existing identity. In
`run-as agent { echo hi }; echo human`, the second `echo` runs as the original caller.
Preparation checks concrete stages
before dispatch. Arguments supplied by upstream output are checked when bound.

Notebook runs use the notebook's agent profile and keep the cell's disclosure
setting. A manual run does not create a chat or send the command to a model.
**Auto-evaluate** can run `run-as agent { ... }` when the whole expression
is read-only, including nested blocks. The selected agent profile and saved
rules still apply. Automatic runs never open approval prompts. Use **Run**
to request approval. Automatic `safety preflight` previews use the same profile. Preflight walks both branches of an `if`,
row blocks and `for-each` templates without running them. **Deferred** means
that a decision needs a concrete value from the pipeline. A rule that denies
the entire command can still produce **Deny** before those values are known.

In the review dialog, choose **One call** and **Submit** to approve once.
A one-call denial applies only to the waiting call. **Stop** cancels the job.
**Continue** leaves error handling to the command, so a loop that keeps
errors can proceed to its next row. Saving an agent denial with selected
arguments makes it apply to future matching calls, including later calls
in the current job.

Use **Inspect current policy and preview a rule** on a pending or completed
chat call to compare the stored decision with today's policy. The CLI can
test a proposed expression against a command without saving or running it.

```text
safety rule test --preview-rule 'require-review' -- 'echo example'
```

The evaluator distinguishes an explicit `require-review` from an unmatched
rule. A matching denial wins. For explicit review, use **One call** and
**Submit**. A reusable grant alone cannot answer that prompt.
**Save for future agent calls** changes policy and leaves the historical
call closed. The CLI equivalent for proposing a
change is `safety rule add --expression '<rule>'` followed by rule review.
The running policy controls who can make that change.

For a reusable permit, select the fields that must match. All selected paths
must match, including nested fields. Leaving the selection empty keeps the
exact match. For example, to permit one matching invocation in this chat
within eight hours, use the current pending revision and a stage with a
visible `tenant` field.

```text
review respond <CHAT> <CALL> --revision <REVISION> --decision permit --scope thread --argument-match fields --match-argument tenant --max-uses 1 --grant-timespan PT8H
```

To refuse this call and save a matching denial for the first stage, use
`--decision deny --save-deny-stage 1 --match-argument tenant` instead of
the permit flags. A caller with no eligible reviewer cannot continue past
a required review. The [restricted inventory example](plans/shell-planning-and-authorization.md#step-6b-enforce-release-to-each-recipient)
uses an opt-in host API. An ordinary `where` in the shell or notebook
does not enforce a subscription policy.

A live stream belongs to the caller that produced it. Reading a stream owned
by another caller requires a grant, even for a command such as `count`.
Passing the stream through `echo` or an `if` branch preserves its owner.
Formatting a workspace handle shows its stream ID. Use `$heard | snapshot`
to read the rows retained so far. The live notebook viewer still shows
rows as the producer publishes them.
Preflight includes every possible branch producer. A job or stream listing
requires read access to every entry it would return. Watching a job also
requires permission to subscribe.
The standalone shell applies the active profile to `run-as agent` and stops if approval is needed.

**Run all** starts nonempty code cells in notebook order. It waits for each
cell to finish, including any review or approval. Append `| background` to
let the next cell start once the live output handle is available. Assigned
handles are available immediately at that point, even before the first row
arrives. A failure, denied approval, or edit to queued code stops subsequent
launches. This includes a background job failing while Run all is still in
progress. **Stop run all** cancels the foreground cell and skips queued work.
Previously launched background jobs keep running.

Open **Shell → Examples** and select **Create copy** to start an editable
notebook. Creating a copy leaves the original template intact and runs no cells.
Use **Append example** in an existing notebook to add its cells there.

Live result tables start in delivery order. **Ordinal** counts from one across
the whole stream, including both successful and failed items. **Received** shows
the arrival time for each batch. These columns belong to the viewer and leave
the pipeline value unchanged.

Notebook cells, Agent Chat tools and background jobs show **Info** and higher
by default. Expand **Logs**, choose a level and enter a filter. Click a row to
inspect its details. **Copy** copies one record. **Copy filtered** includes all
matching records still retained, even those outside the viewport. Each run
retains up to 2,048 records.

Choose **Live voice** for a [continuous microphone example](../crates/ui_egui/assets/live-voice.notebook.json).
The `pause "Continue to stop listening"` cell waits for a click on **Continue**
while the microphone and reply pipeline keep working. In an interactive
terminal, press Enter. A noninteractive invocation without a responder fails.
Cancelling the pause skips the remaining cells. In that case, run
`$heard | cancel` manually to stop recording. Consumers can finish processing
the rows already received. Use `$heard | snapshot | ? | last 5` to see the
latest five successful items without waiting for the stream to close.

Rich results show successful and error payloads in separate tables. Text and
tree views preserve their original order. Click the stop icon in the gutter
to request cancellation. Open **…** and choose **Detach from cell**
to stop waiting without assuming the job has stopped. If the run has its own
provider process and cancellation stalls, **Force terminate** in the same
menu kills just that process. Unfinished work may be lost.

Redirecting a live `ct shell` stream writes one compact JSON value per line.
For example, in PowerShell, use
`ct shell 'transcriber microphone transcribe words' | ForEach-Object { $_ | ConvertFrom-Json }`.
Use `ct --output json shell '<expression>'` to write a single JSON array as
rows arrive. An open array needs its closing bracket before a document parser
can consume it. Diagnostics stay on stderr. If the final item type is
`Result`, even one top-level `Err` causes a failing exit status after the
last item. Use `| ?` to keep successful payloads or `| try` to fail immediately.

Click the play arrow beside the editor or press Ctrl+Enter to run the cell
and keep typing there. Shift+Enter runs and advances. Hover over a cell or
focus its editor to reveal the toolbar. **▶↑** runs the code cells above the
current cell. **▶↓** starts with the current cell and runs through the end.
Use **…** for **Auto-evaluate**, **Trace pipeline**, trust and sharing settings.

Click the gutter or the number below the play arrow to select a cell.
Ctrl-click toggles individual cells and Shift-click selects a range. Drag
the gutter of any selected cell to the insertion line, or use Alt+Up and
Alt+Down. Moving preserves IDs and results. The **Cells** menu shows the
selection count. **Copy cells** and **Cut cells** copy source in notebook
order. **Paste cells** inserts copies after the selection or appends them
if no cells are selected. Copies start private with fresh IDs. Review pasted
code before running it. Ctrl+C, Ctrl+X and Ctrl+V act on cells while the
gutter has focus and on text inside an editor.

Enable **Trace pipeline** before running a cell such as
`[1,2,3] | where { $_ > 1 } | count`. Expand **Result** and select a
stage under **Pipeline trace** to compare its input and output. For example,
select **where** and click a surviving row to highlight its connection.
**Row links** uses the original indices recorded by filters, maps and
projections for up to 2,048 materialized input rows. Turn it off to inspect
both values in detail. **Final result** returns to the normal output.

Switching stages never reruns a command. The trace stays in this window and
captures up to 64 stages from a human-initiated run. It omits per-row
subexpressions and live handles. A hidden output clears previously captured
values and connections.

The **Variables** table shows names, data types and short previews. Expand
a row to rename or remove the variable, inspect its **Value**, or browse its
**Shape**. Each view has independent presentation tabs, just like a cell
result. Copying **Facet Pretty** or **Text** strips terminal styling.

Click the cell ID beside **Logs** to copy a shell command for the latest
completed result in this session. Paste it into a later cell and run it.
The command includes both UUIDs, so reordering cells preserves the reference.

```text
notebook cell output show <cell-id> --notebook <notebook-id> | try
notebook cell output show <cell-id> --notebook <notebook-id> | match Err | select message
```

Use `try` to work with the successful value. An error opens in **Text** with
the original diagnostic. Expand **Result** and switch to **Rich**, **Tree**,
**JSON** or **Facet Pretty** to inspect `message`, `causes`, `spans` and
`report`. Full results stay in memory by default. Another shell or agent chat can
read the result through the open window when the cell is **Shared with agent**.
Add `--pid <window-pid>` to select a specific window. Window reads carry the
structured value or diagnostic across processes. Hidden outputs and private
cells remain unavailable through this interface. `notebook cell list` includes
`output_type` when the shell can infer it or has a matching successful run.

#### Save notebook results and variables

Choose **Save execution results** from the cell's **…** menu to keep its
latest result and named assignments. To remember just your selections, select
the cells that prompt you and use the same control in the selection toolbar.
Choose **Cells → Select all** to include every current code cell. In Variables,
use **Saved variables** to save a name independently of its producing cell.
Removing a variable clears the stored value. Its save preference applies again
on the next assignment. To stop saving it, turn off **Save variable**.

The standalone CLI supports these operations. Replace the placeholders with
the notebook and cell UUIDs. CLI preferences apply to subsequent runs.

```text
ct notebook persistence <notebook-id>
ct notebook persistence <notebook-id> --cell <cell-id> --save
ct notebook persistence <notebook-id> --variable checked-groups --save
ct notebook persistence <notebook-id> --variable checked-groups --forget
ct notebook persistence <notebook-id> --cell <cell-id> --clear
ct notebook persistence <notebook-id> --clear
```

On Windows, notebook expressions, history and save preferences roam in
`%APPDATA%/cloud_terrastodon/data/notebooks/<id>.ctnb`. Chat history lives
in `%APPDATA%/cloud_terrastodon/data/agent-chat/chats`. Approval settings
stay under `config`. The app only reads the new paths and format. Values stay in
`%LOCALAPPDATA%/cloud_terrastodon/notebooks/<id>.ctnb.data`. Demo accounts
use `demo/<account-id>/` below each notebook directory.

History keeps up to 256 recent text previews in memory for this session.
Hidden output is excluded. Output text stays out of the roaming journal.
Nested cell runs and agent runs leave saved values unchanged. A standalone
user run updates saved values and invalidates a previous result on failure.

Saved data uses native JSON values in a local payload dictionary and may
contain sensitive information. **Clear all saved notebook data** removes
stored values while keeping preferences and live results. Removing a variable
also preserves its save preference. Rename a temporary variable to a saved
name to persist its current value. Cache cleanup leaves saved data intact.
Reopening loads available snapshots without running the cells. Rerun a cell
to refresh a stale snapshot. Unsupported types and live streams may require
a fresh run. Custom Text renderers fall back to Facet Pretty after restart.

Each notebook code cell has **Auto-evaluate** enabled by default. It runs
permitted read-only expressions after a short pause in typing. An Ask returns
the cell to idle with **Select Run to review permissions**. Assignments use **Run**
and pasted or imported code uses **Run (Review)**. **Run once** approves that
run. **Trust this cell and run** skips further review for direct edits in the
current window. A new paste requires review again. When `shape` can determine
the result type from the commands and the saved variable's schema, the notebook
can show that type immediately without requesting review or fetching data.
Expand a nested type in the notebook preview to inspect its members.
For example, `$checked-groups | shape` lets you expand the type of `account`.
`1 | shape` describes an `i64`. Use `shape show AzureResourceGroup` to inspect a
registered type by name or `shape list` to list the available types. `shape show`
accepts either a type name or pipeline input. Use `--depth <levels>` to include
more levels in the result.
Inside a row block, place `shape` before any inner row operations, or inspect
the result of the enclosing command.

Use `select value.auth_source` or `select groups[0].name` to follow nested fields.
An exact key containing a dot takes precedence when present.
`flatten` (or `flat`) unwraps a singleton or joins one level of nested lists.
`get *` joins one level and always returns a list. `get **` joins all levels.
`is` compares pipeline output with a JSON value. Use `is 1` for equality,
`is not null` to exclude null, or `count | is >= 1` to check for at least
one row. The operators `==`, `!=`, `<`, `<=`, `>` and `>=` also accept
`eq`, `ne`, `lt`, `le`, `gt` and `ge` after `is`, with an optional leading
hyphen as in `is -ge 1`. Ordering requires comparable values of the same type.

`get` and `project` are aliases for `select`. Use `select { ... }` to return
the calculated values, or `map { ... }` (also spelled `% { ... }`) to keep
each source item with its result. A list mapped this way yields
`{ "key": ..., "value": ... }` entries, including duplicate keys. For a
single record, either block returns the result of evaluating it once.
`map FIELD` and `% FIELD` remain shorthands for `select FIELD`.

Row pipelines in `map`, `map --values`, and `select` run concurrently by
default with no per-map limit. Concurrent maps publish completed results as
they arrive. Use `map --stable { ... }` to preserve input order while work
overlaps. Projection with `select` keeps input order. Use
`map --throttle-limit 4 { ... }` to let at most four rows run at once, or
`map --no-parallel { ... }` to process one row at a time. Each nested map
can set its own limit.

Each nested block adds a pair of bindings.
`$0` holds the outer block's input and `$1` holds its current item.
`$2` and `$3` hold the next map's input and current item. Deeper maps continue
with `$4` and `$5`, and so on. `$_` refers to the innermost current item.
When the outer input is a single record, `$0` and `$1` both refer to that record.

Dot paths select fields and zero-based list indices, as in `$3.id` and `$0.0`.
This example adds the first number of each inner list to each item in that
list. It returns `[[20, 30], [60, 70]]`.

```text
[[10, 20], [30, 40]]
| select { $1 | select { $2.0 + $3 } }
| as json
```

This cell keeps the selected groups as keys and their direct members as values.
Expand a group row in the notebook to see its member table. Append `| as json`
to see the same key-value entries as JSON.

```text
var show checked-groups
| % { $0.groups | % { az ad group member list --group-id $3.id @$0.account } }
```

Inside a row block, `@` before a row reference supplies named flags from a
typed record. For example, `@$0.account` supplies the tenant, account, and
authentication source captured with the group selection. Each present field
needs a unique compatible flag type. An ambiguous match or a flag supplied
twice produces an error.

The following projection gets group reports using the tenant recorded with
the group selection.

```text
var show checked-groups
| select { $0.group_ids | select { az ad group show --group-id $_ --tenant $0.tenant_id } }
| as json
```

Each row above contains the array of reports returned by `group show`. Append
`| select { $_.0 } | project group, members, owners` to turn each single-ID result
into a record with those three fields. You can also build records explicitly
from IDs and separate requests.

```text
var show checked-groups
| project group_ids
| select { group_id = $_,
      members = az ad group member list $_ --tenant example --account entra,
      owners = az ad group owner list $_ --tenant example --account entra }
```

`where` (or `?`) keeps rows with a true predicate. `extend` adds or replaces
fields on record rows. A field expression can use `as json` to store JSON text.
For `Result` rows, `| ?` or `| where` without a predicate extracts the
`Ok` values. The same commands keep `Some` payloads or true Booleans.
Strings and numbers require an explicit predicate. Use `| match Err`
to inspect error payloads or `| try` to extract one layer and fail the
reader on the first `Err` or `None`. The original stream keeps its data.

A manual notebook run can pass row text to a provider. Cloud Terrastodon
checks each bound request against the run's permissions before dispatch.
Automatic evaluation and agent row expressions cannot invoke the provider.
For example, these stages take successful transcripts, ask for a reply to
each one and submit successful replies to speech synthesis in order.

```text
$heard | ? | map --stable { $_ | ollama run MODEL }
| select value | ? | map --no-parallel { $_ | tts say }
```

```text
[1, 2, 3]
| ? { $_ >= 2 }
| select { item = $_, plus_one = $_ + 1 }
| extend { json = $_.plus_one as json, b = 4 }
| as json
```

### Review group access against a work item

To reuse locations across reviews, open the work item and press **Ctrl+D**.
Save it as **CLI** to keep its account or **Portal URL** to choose an account
on each open. In **Entra groups**, check the groups and choose **Favorite
selection**. The toolbar star on the inventory saves the inventory page.

To capture a work item directly, choose **Store as variable**. Inspect the
saved revision and its custom fields in **Variables**. This CLI command
returns the corresponding typed record.

```text
ct az devops work-item show 123 --org example --project Example --account devops --tenant example --no-cache
```

Open **Notebook Examples** and create **Group access review**. Its first
two code cells declare the inputs for the review.

```text
solicit work-item as AzureDevOpsWorkItem
solicit checked-groups as ShellEntraGroupSelection<EntraGroup>
```

**Check notebook** checks code cells in order without executing them. It tracks
declared inputs and assignments, checking later projections when the output
shape is known. It cannot verify service responses or actual field values.

**Run all** lets you answer consecutive input prompts in either order.

1. Choose **Favorites** at either prompt, even if the bar is hidden.
   Open a compatible destination and check its account. For groups, resolve
   any missing or denied IDs before continuing.
2. Choose **Store as variable and return** or **Store selection as variable
   and return**. The original cell preselects the temporary variable. Work
   items use the last saved revision. Edits in progress stay in the editor.
3. Select **Submit** to copy the value to the requested name. Repeat for the
   second prompt. The original temporary variables remain available.

You can also choose **Browse** and follow a compatible link in the favorites
bar. Without a favorite, find the item, store it as a variable in the waiting
notebook and select it manually when you return to the editor.

Later cells wait until both assignments finish. For your own prompts, use a
unique short type name or the qualified name copied from **Registry → Types**.

Replace `Custom.MemberEmails` and `Custom.OwnerEmails`
with the work item's field reference names. Use one email address or UPN per
line. `from html` extracts text and line breaks from rich-text fields and
preserves line breaks in plain-text fields.

Run the cells in order. The notebook looks up addresses with the account and
tenant captured by the group selection. It reports unresolved addresses and
ambiguous matches separately. Comparisons use only uniquely matched object IDs
from the groups' tenant. Until every address is resolved, an unmatched group
user may still correspond to an address on the work item.

The notebook fetches direct user members and owners once so both comparison
directions use the same saved lists. Expand a group in a result to inspect its
unmatched users. Rerun the capture cells for a fresh snapshot.

The invitation follow-up parses the work-item URL in the notebook and passes its
organization to `ct az devops org show <organization> --require-tenant`. If that
is a different tenant, it checks unresolved addresses there using that tenant's
default Entra account. A unique match there
is a reason to check whether the person needs a B2B invitation to the groups'
tenant. An existing guest might use a different address. Review ambiguous or
unresolved addresses before changing access.

```text
var show actual-members
| map --values { $_ | set-diff --against expected-members --key id | select missing }
```

`map --values` changes the value on each source key, so the results stay under
the original group rows. `set-diff --key id` retains the full unmatched
records under `missing` and `unexpected`. The template is also available as
[notebook JSON](../crates/ui_egui/assets/group-access-review.notebook.json)
for import.

**Copy notebook** exports the cell sources for reuse. Each code cell shows its
trust state. Use the cell menu or **Trust all cells** to trust reviewed code in
the current notebook. Trust, results, and variables live in the window session.
