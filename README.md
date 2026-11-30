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
ct account login <account-id>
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
The agent can request a typed shell expression. Tool approval and approval of
the parsed command are separate. Azure resource-group reads always ask at the
command step and require both `--account` and `--tenant`.

Run the same expression directly from the CLI by passing it as one argument.
Start Azure commands in the expression with `az` or `azure`. Direct runs use
the usual Azure CLI identity defaults.

```pwsh
ct ollama shell 'time'
ct ollama shell 'az resource-group list --tenant ssc --account admin | limit 3'
```

Separate commands with `|` to pass each result to the next command. `limit N`
and its alias `top N` take the first rows from a list. `echo` with no text passes
its input through. Use `limit` to keep list results within Agent Chat's 16 KiB
tool output budget.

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
