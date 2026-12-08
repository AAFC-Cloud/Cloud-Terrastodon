<div align="center">
    <h1>☁🐘 Cloud Terrastodon</h1>
    <img src="media/logo.png" width="230">
    <br/>


![Visitors](https://api.visitorbadge.io/api/visitors?path=https%3A%2F%2Fdeepwiki.com%2FAAFC-Cloud%2FCloud-Terrastodon&countColor=%23263759&style=flat) [![Ask DeepWiki](https://deepwiki.com/badge.svg)](https://deepwiki.com/AAFC-Cloud/Cloud-Terrastodon)


[Voir la version française](./README.fr_ca.md)

</div>


## Description

A CLI tool and SDK for interacting with Azure and Terraform.

[Video demonstration from Azure Terraform September 2024 Community Call](https://youtu.be/HtLdT7TZwOI?t=701)

See also: https://github.com/Azure/aztfexport

## Installation

Grab the latest version from the [GitHub releases page](https://github.com/AAFC-Cloud/Cloud-Terrastodon/releases)

## Usage

Double-click the executable in Windows File Explorer to launch the graphical
interface. From a terminal, run it without arguments to open the interactive
terminal menu, or use `ct egui` to launch the graphical interface.

![A terminal showing a list of commands](./media/main_menu.png)

The most helpful commands are "pim activate" and the "browse ..." ones.

For Azure CLI authentication, establish a Cloud Terrastodon login for an
explicit tenant ID or tracked alias. The add command returns the account ID:

```pwsh
ct account add azure-cli --name admin --tenant example-tenant
ct account login azure <account-id> --source azure-cli
ct az subscription list --tenant example-tenant --account admin
```

This login persists in Cloud Terrastodon's own store. A separate `az login`
does not populate it, and token acquisition does not start an implicit login.
Azure DevOps bearer requests need a tenant; PAT authentication can omit it.
See [authentication sources](docs/authentication.md) and the
[crate migration](docs/auth-execution-migration.md).

Launch the graphical resource browser with `ct egui --tenant example-tenant --account admin`.
Its header searches the resource inventory, and its account
picker switches between registered, signed-in Azure accounts and credential
sources without changing CLI defaults. The left navigation and service tiles
filter the same inventory. Use Refresh to acquire fresh resource data; search
and subscription filters otherwise operate locally. After signing in again
from the CLI, restart the GUI to use the replacement session.

`cloud_terrastodon az subscription list` lists subscriptions grouped by tracked
tenant, with tenant IDs, names, aliases, and links to subscriptions in the Azure
portal. Tenants with unavailable authentication appear with an error while other
tenants continue. Use `--tenant <ID|ALIAS>` to query one tenant.

Subscription output defaults to coloured text in a terminal and JSON when stdout
is redirected, including PowerShell pipelines. Override this with the global
`--output-format text` or `--output-format json` flag:

```pwsh
cloud_terrastodon az subscription list
cloud_terrastodon az subscription list --tenant agr --output-format json
cloud_terrastodon az subscription list --output-format facet-pretty
$tenants = cloud_terrastodon az subscription list | ConvertFrom-Json
$tenants.subscriptions
```

Use `--output-format facet-pretty` to inspect the underlying tenant and
subscription data with Facet's pretty printer.

Azure DevOps [build commands](docs/AZURE_DEVOPS_BUILDS.md) list build runs,
definitions, and definition folders, and prune empty folders with an optional
`--dry-run`. They support the same global output formats and require explicit
`--org` and `--project` selectors:

```pwsh
ct az devops build definition list --org example-org --project example-project --tenant example-tenant
ct az devops build list --org example-org --project example-project --tenant example-tenant
```

Azure DevOps commands accept an organization URL or name through `--org`.
Project-scoped commands require a project ID or name through `--project`.
Configured organization/project defaults are not used.

Azure [virtual-network commands](docs/AZURE_VIRTUAL_NETWORKS.md) list and show
virtual networks and subnets using typed name/ID selectors and tenant selection.
List commands return collections; show commands require exactly one match and
return a single record. Subnet commands can filter across all virtual networks
matching `--vnet`:

```pwsh
ct az vnet list
ct az vnet show example-vnet
ct az vnet subnet list --vnet example-vnet
ct az vnet subnet show example-subnet --vnet example-vnet --output-format json
```

Use [source hunt](docs/SOURCE_HUNT.md) to count file extensions by local Git
repository, inspect remotes, and sort the JSON report in PowerShell:

```pwsh
ct source hunt 'C:\source\repos' --extension php --extension js --extension ts
```

### Demo mode

Open **About → Demo mode** in egui and choose an account. The demo workspace
shows that account and its associated tenant. Agent Chat can discover and use
only that identity, including when a command names an account or tenant explicitly.
The regular tabs, chat threads, and approval rules are kept separate. Stop demo
mode to return to the regular workspace.

To configure demo mode before opening egui, use the account alias or ID.

```pwsh
ct egui demo-mode set demo-account
ct egui demo-mode clear
```

### Local Ollama chat

Start an Ollama daemon with an installed local model, then run:

```pwsh
ct ollama model list
ct ollama run qwen3 --tools
ct ollama run gemma4 --image photo.png --prompt "Describe this image"
```

Omit `--prompt` for inline chat. Use `/image <path>` to attach an image to
the next message, `/clear` to clear the conversation, and `/bye` to exit.
Press Ctrl+C during generation to cancel that reply and return to the prompt.
Use a tool-capable model with `--tools` to enable the registered `echo` and
`get_current_time` tools. Image inputs require a vision-capable model.

Use `--host` to select another loopback Ollama address. Chat uses models listed
as installed locally by the daemon. Ollama's
[local-only mode](https://docs.ollama.com/faq#how-do-i-disable-ollamas-cloud-features)
disables cloud features at the daemon. Cloud Terrastodon keeps chat history in
memory and excludes prompts, replies, and attachments from REST artifacts.

In egui, open **Agent Chat** to start a thread, browse installed models, or
review tool permissions. Threads and attachments live for the window session.
Select a model card to start a thread. Press Enter to send or Shift+Enter for a
newline. Paste an image or drop a PNG or JPEG onto the chat to attach it. Use
**Copy conversation** to export the transcript and errors. **Copy with tool
results** includes the full JSON of retained results, including private results.
**Copy with result shapes** includes field names and types for retained results.

Use **Rename chat** in the thread menu, or copy its thread ID and run
`ct agent thread rename <thread-id> "New title"` while the thread is open.
The first turn asks models with tool support to name their own thread when
title changes are allowed. A title chosen by the user takes priority.
Open **System prompt** in the Agent Chat navigation to edit the template for
new threads or preview a thread's rendered prompt. Use `ct agent prompt show`
to read the saved template, `ct agent prompt set "<prompt>"` to update it,
and `ct agent prompt template` to see the built-in instructions.

The **Tools** page manages separate approvals for the Ollama tool call, shell
commands, and result sharing. Account, tenant, and resource-group list commands
ask by default, as does `agent prompt set`. The GUI and CLI share saved
preferences. Command rule edits apply to the next tool call. Tool and result
sharing settings apply when the next turn starts. Use the approval selector next
to **Send** to apply additional restrictions for the thread's next turn.
**Default** uses saved settings, **Always ask** asks at otherwise automatic
approval gates, and **Read-only** blocks writes while keeping the rules for reads
and transformations. `agent prompt show` allows by default.

```pwsh
ct ollama approvals list
ct ollama approvals set 'azure resource-group list' ask
ct ollama approvals set tool-result-sharing ask
ct ollama approvals settings
ct ollama approvals settings --max-result-bytes 32768 --unknown-context-bytes 4096 --force-approval
ct ollama approvals settings --use-configured-rules
```

Agent Chat shows each pipeline stage and its approval decision inline.
**Permit always with these arguments** matches parsed values. Named flags can
appear in any order. Positional and repeated values retain their order. For an
authenticated command, the approval records the resolved identity, so the
same account and tenant match whether supplied by ID or alias.
**Permit always with any arguments** matches the command regardless of its
arguments.

**Permit reads for this scope in this thread** approves registered read
commands for the resolved account, tenant, and authentication source. Azure
DevOps grants also bind to the organization. The **Read grants** menu next to
**Approvals** lists active grants and lets you revoke them. Deny rules and
**Always ask** still apply, and tool and result-sharing approvals stay separate.

**Refine permissions in new chat** opens a separate thread with the same model
and the selected command. It starts with a runnable test command and generated
help for `agent rule`. The refinement chat can test rules speculatively.
It can propose changes for that command, and each write requires approval.
Review the saved proposal in **Tools**, then use **Retry** in the original
thread to recheck the pipeline.

List results with a known Facet row shape open as searchable, sortable tables.
Right-click supported identity cells to switch their representation. JSON,
Facet Pretty, and Text remain available from the format picker.

Conditional rules compare all their supplied flag values. For example,
`--account personal` and `--account <guid>` are distinct conditions. `rule test`
checks the policy without looking up an account or executing the pipeline.

A matching deny takes precedence. Exact rules take precedence over conditional
rules, which are ranked by the number of matching conditions, with Ask winning a tie.
When no rule matches, the command uses its fallback approval setting.
A new rule or revision awaits review. Use **Enable** or **Keep disabled** in
**Tools**, or review the revision from the CLI. While a replacement awaits
review, the last enabled revision remains in force. Keeping the replacement
disabled turns off the rule. User IDs can use lowercase ASCII letters,
digits, hyphens, underscores, and dots. The `built-in:` prefix belongs to
shipped rules. Legacy `command-rules.txt` entries and identity toggles are
retained in the rule catalogue when the approval policy is next saved.
Rules whose commands or argument conditions no longer resolve appear with a
diagnostic in **Tools** and `ct agent rule list`. Use `agent rule add --id` with
the existing ID to propose a corrected revision.

```pwsh
ct agent rule list
ct agent rule add --id personal-resource-groups --command 'az resource-group list' --exact-arguments '--account personal --tenant personal' --action permit
ct agent rule review personal-resource-groups --revision 1 --decision enable
ct agent rule test -- az resource-group list --account personal --tenant personal
ct agent rule test -- 'account list | select alias, namespace'
```

Expand a retained result to view it as JSON, Facet Pretty, or CLI text.
With result sharing set to Ask, a result that fits the context allowance gets
its own **Share once** decision. Diagnostics from an executed shell command
follow the same sharing rules and size limits. If a diagnostic is too large,
`tool-result show <index> | select '<text>'` can retrieve matching error lines.

Oversized results stay in the thread. The agent receives their index and can
inspect them through a new pipeline without rerunning the original command.
Command and sharing preferences also apply to that pipeline.

```text
help
help list --short
help | select subcommands | select path
agent rule help list
help agent rule add --text | select -- --exact-arguments
help az resource-group list | select arguments
tool-result list
tool-result show 0 | shape --depth 2
tool-result show 0 | limit 5 | select name
az resource-group list | select name | shape
```

Shell help returns a structured command tree with arguments and subcommands.
Pass a command path to `help` to inspect that command. `help list --short`
returns one command path per row. Use `--text` to pipe the rendered help through
`select`, which keeps lines containing the supplied text. Use `--` before a
search string that starts with a dash.

A pipeline ending in `shape` uses the known command output types when it can
work out the shape statically. Only `shape` runs in that case. Inspecting a
resource-group schema this way requires no Azure account or tenant.
When the input has a known set of fields, `select` and `map` reject unknown
keys during preflight and list the fields you can use.

Agent Chat can run `account list` and
`az tenant list` with command approval to look up configured identities. Azure
resource-group reads require both `--account` and `--tenant` by default.
Toggle the shipped identity rules individually in Agent Chat's Tools settings.
The CLI lists them under `built-in:azure-explicit-identity` and
`built-in:azure-devops-explicit-identity`. Pass the selected ID and revision
to `ct agent rule review` with `--decision enable` or `--decision keep-disabled`.
`az dev-ops org list` lists the local registrations visible in the current account scope.
`az dev-ops org show <organization>` reads a locally tracked organization's URL
and tenant association and asks for approval by default.

Run the same expression directly from the CLI by passing it as one argument.
Start Azure commands in the expression with `az` or `azure`. Direct runs use
the usual Azure CLI identity defaults.

```pwsh
ct ollama shell 'time'
ct ollama shell 'az resource-group list --tenant ssc --account admin | limit 3'
ct ollama shell 'az tenant list | select tenant_id, aliases, default_account'
```

Separate commands with `|` to pass each result to the next command. `limit N`,
`top N`, and `head N` take the first rows from a list. `last N` and `tail N`
take the last rows in their original order. `account list | limit 5`
selects the first five account profiles. `select FIELD` extracts a value from
each record, and `select FIELD1, FIELD2` keeps those named fields on each record.
`map FIELD` is shorthand for a field projection. In the shell notebook,
`map { ... }` keeps each list item with the result of its row expression.
`echo` with no text passes its input through.
`from json` parses JSON input. Add `as <registered-type>` to decode it as that
Facet type, for example `echo 00000000-0000-0000-0000-000000000000 | from json as AzureTenantId`.
`from string as <registered-type>` uses the type's string parser and keeps
the result available for field selection. The shell and notebook can extract
the organization from a work-item REST URL.

```text
echo 'https://dev.azure.com/example/_apis/wit/workitems/123'
| from string as AzureDevOpsWorkItemUrl
| select org_id
```

The **Tool result limits** controls cap serialized JSON per result at 16 KiB by
default. When Ollama reports the runner's context size, Agent Chat also subtracts
the last reported token usage and reserves a quarter of the context window. It
budgets one token per JSON byte and deducts results already shared since the last
model response. When the runner size is unknown, a separate allowance defaults
to 2 KiB across those results. An oversized result stays in the thread with the
byte allowance shown. Zero disables sharing under the corresponding limit.

## Caching

Note that Cloud Terrastodon uses a caching strategy to avoid refetching information, reducing the time it takes for consecutive actions. However, this cache can sometimes get out of date before the automatic expiry window.

You can run

```pwsh
cloud_terrastodon clean
```

to purge the cache.

## Development

Cloud Terrastodon uses TeamDman's independent Facet and Figue fork packages:
`teamy-facet-*`, `teamy-figue`, and `teamy-figue-attrs`. These are separate from
the official upstream packages. Dependency aliases retain Rust import names
such as `facet` and `figue`.

[Cargo.toml](Cargo.toml) defines the selected dependency versions and sources.
See [the dependency guide](docs/UPDATING_FACET.md) for the fork update workflow.

Add CLI equivalents for new egui data pages and actions. See
[CLI and egui parity](docs/cli-egui-parity.md) for the rule and recent audit.

For a small CLI with your own arguments and subcommands, see
[Reusable applications](docs/REUSABLE_APPLICATIONS.md) and the independently tested
[single-file consumer example](examples/standalone-cli).

### Dependencies

- [Azure CLI `az`](https://learn.microsoft.com/en-us/cli/azure/install-azure-cli#install)

### Setting up your development environment

Install the windows sdk and visual studio dev tools

- https://developer.microsoft.com/en-us/windows/downloads/windows-sdk/
- https://visualstudio.microsoft.com/visual-cpp-build-tools/
    - [x] Desktop development with C++


### Tracy profiling

Install `teamy-profiler` from the profiler repository and ensure
`tracy-capture.exe` is available on `PATH`:

```pwsh
cargo install --path C:\path\to\teamy-profiler --locked
```

Run the default resource-list capture or provide another Cloud Terrastodon
command:

```pwsh
.\run-profiler.ps1
.\run-profiler.ps1 az resource list
```

The wrapper writes the Tracy capture, target logs, top-span CSV, and run
manifest under `tracy/`. Open the `.tracy` file in Tracy Profiler or
summarize it with `teamy-profiler tracy csv export`.

## Copyright

Copyright belongs to © His Majesty the King in Right of Canada, as represented by the Minister of Agriculture and Agri-Food, 2025.
