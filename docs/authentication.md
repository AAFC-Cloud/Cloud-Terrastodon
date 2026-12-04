# Authentication

Cloud Terrastodon accounts identify a principal within a tenant or service
namespace. Each account has a stable `CloudTerrastodonAccountId`, a scoped alias,
registered credential mechanisms, and a preferred source. Requests retain the
resolved account ID, concrete source, and Entra tenant where applicable; the
executor's shared provider holds credentials and token caches.

Account aliases such as `admin` and `user` are scoped to an Entra tenant, an Azure
DevOps organization/Server collection for PATs, or a Gitea instance. Entra accounts
can acquire the Graph, ARM, Azure DevOps, Key Vault, and Container Registry
audiences supported by their provider. An organization or project remains request
scope, independently of the tenant that issues a bearer token.

## Managing accounts in the desktop app

Run `ct egui` and open the account menu at the top right of an Azure page. Select an account card
to use its preferred source, or pick a source on the card. A signed-out source
starts sign-in. Azure CLI also offers **Device code**. Azure pages use the selected
Entra account and source for that tab. The header shows its alias, tenant, and
email and photo when Microsoft Graph supplies them. The email and photo stay in
memory. Ctrl-click **Resource groups** or duplicate the tab to open a second view,
then choose a different account in that view. New tabs start with their opener's
selection and can change independently.

**Manage accounts** opens **About → Accounts**. The table lists every registration,
including Azure DevOps PAT, Gitea, and Helix accounts. **Add account** registers a
credential mechanism. Select an account in the tab to sign in, add or change its
preferred source, import a legacy session, rename it, sign out, or remove it. Manage
Azure DevOps and Gitea defaults in their account details. Open **DevOps
organizations** from the sidebar and select an organization to browse its
**Projects**. The organization workspace lets you use
an Azure account or a signed-in PAT account for that organization. Its breadcrumbs
lead back to the organization and the organization list. Ctrl-click a navigation
item or link to open it in a background preview tab.

Choose **Sign in with device code** when signing into an Azure CLI registration
from the Accounts tab. The sign-in window shows the code, a copy button, and the
Microsoft sign-in link.
For an existing Azure CLI session, choose **Replace using device code** in the
**Sign in again** confirmation.
After signing in, you can retry in the same window. Use **Reload** to pick up
account changes made in the CLI.

Use `ct account rename <account> <new-name>` to change an alias from the CLI.
The account's ID, credentials, and defaults remain associated with it.
To force device-code sign-in, use
`ct account login azure <account> --source azure-cli --device-code`. Add
`--reauthenticate` to replace an existing Entra session. Replacing a Helix
session uses `ct account login helix <account> --server <server> --reauthenticate`.

When Azure CLI reports `AADSTS70043`, Conditional Access sign-in frequency
requires a fresh sign-in. Cloud Terrastodon reports the code and the exact
account and tenant. In egui, choose **Sign in again** for that account's Azure
CLI source. The matching command is
`ct account login azure <account> --source azure-cli --reauthenticate`.

Agent Chat can request `account login azure` for a specific account with an explicit
`--source azure-cli` or `--source browser`. Each launch requires confirmation.
Complete authentication in the account sign-in window, then tell the agent
when to retry. Sign-in prompts stay in the account UI.

Open **About → Azure tenants** to browse tracked tenant IDs, their aliases, and
their default accounts. Open a tenant to set it as the **Default tenant** and
choose its **Default account** from the registrations in that tenant. Choose
**None** to clear that tenant's account default. You can also edit aliases or
forget the tenant from its details page.
Track a new tenant before
registering an account in it. **Discover from Azure CLI** reads the local Azure
CLI account list. **Load directory details** uses the selected Azure account if
it matches that tenant, or the tenant's configured default account and preferred
source.

When registering an Entra account in the GUI, choose a tracked tenant or enter
its UUID or alias. **Manage tenants** opens the tenant tab from the registration form.
An account keeps the tenant selected at registration, even if the configured
default changes later. If you registered it for the wrong tenant, register the
account with the intended tenant before signing in.

## Registering and selecting accounts

Register an acquisition source, then explicitly provision its credential session:

```text
ct account add azure-cli --name admin --tenant <tenant-or-alias>
ct account login azure admin --source azure-cli
ct az devops project list --org <organization> --tenant <tenant-or-alias> --account admin
```

The `add` result includes the stable account ID. Authenticated commands accept
`--account` as an ID or alias. With `--account` and no `--tenant`, an Entra account
supplies its registered tenant. For example, `ct az resource list --account personal`
uses the tenant bound to `personal`. If an alias matches multiple eligible accounts,
specify a tenant or use the account ID from `ct account list`. An explicit `--tenant`
restricts selection to that tenant. The account alias `default` is reserved,
ignoring case.

Account management commands accept a UUID or an alias. If the same alias is
registered in multiple scopes, use the UUID shown by `ct account list`.
`account credential add` can resolve an alias within its `--tenant`.

```text
ct account list
ct account show admin
ct account session list --account admin
ct az tenant list
ct account default list
ct account default set <account-id>
ct account default clear <account-id>
```

`ct account list` returns an array of account identities with their aliases,
namespaces, principals, and preferred sign-in sources. Use `ct account show` for
credential registrations and `ct account session list` for sign-in states.
Use `ct account session show helix <account> --server <name>` to inspect the
recorded session for one Helix account and server.

`ct az tenant list` returns tracked tenant IDs, their aliases, and optional
default account IDs. `ct account default list` shows explicitly configured
account defaults across all tenant and service namespaces.

Defaults are deliberate, namespace-specific choices. An explicit `--account`
overrides the default; a missing, incompatible, retired, or removed account
fails without fallback. Changing a default does not change an already resolved
request. Defaults do not supply Azure DevOps `--org` or `--project`.

`--auth-source auto` uses the selected account's preferred registered mechanism;
it does not inspect environment variables, discover credentials, or pick an
ambient Azure CLI account. Explicit `azure-cli`, `browser`, `workload-identity`,
or `pat` selects that registered mechanism. An unavailable preferred or explicitly
selected source fails; another source is never tried implicitly.

Azure CLI and browser share cached results for the same registered Entra
account and tenant. Separate CLI and GUI runs can reuse valid results from the
same disk cache after the selected mechanism passes account admission.
Each mechanism keeps its own sign-in session.

`--auth-source none` rejects authenticated service operations before account or
tenant-default lookup. Local commands do not need authentication arguments.
Account provisioning and cleanup have their own explicit command surfaces.

Interactive Azure DevOps menu actions prompt for the organization, tenant,
account, and source. A blank tenant lets an explicit account supply its tenant
or select an organization PAT. Leaving both selectors blank uses the
organization's configured PAT account default.

Tenant tracking keeps aliases and an explicitly configured CT tenant default:

```text
ct az tenant add <tenant-id> --alias example
ct az tenant default example
```

Bearer requests always contain a concrete tenant, including Azure CLI requests.
Azure commands generally use the configured tenant and its configured account
default when both flags are omitted. `--tenant` takes a tenant UUID or tracked
alias. The string `default` now resolves only as a tracked tenant alias. To
explicitly constrain a command to the configured tenant, pass that tenant's UUID
or alias. `ct az subscription list` lists tracked tenants when neither flag is
provided.

For Azure DevOps, an explicit Entra account supplies the bearer tenant and a PAT
account belongs to the selected organization. An alias shared by eligible bearer
and PAT accounts requires an account ID, `--tenant`, or an explicit auth source
that disambiguates it. Omitting both selectors uses the organization's configured
PAT account default.

## Tracking Azure DevOps organizations

Use the local organization list to keep frequently used Azure DevOps
organizations or Server collections available in the desktop picker:

```text
ct az devops org add <organization> --tenant <tenant-id>
ct az devops org list
ct az devops org show <organization>
ct az devops org remove <organization>
```

Pass a cloud organization name or the full organization or collection URL.
`--tenant` is optional. Running `add` again updates the saved tenant and
omitting it clears the association. These commands manage the local catalogue.
Azure DevOps requests still select credentials and organization scope
explicitly. In the desktop **DevOps organizations** page, **Track organization**
saves to the same catalogue. Open an organization's **Overview** to edit its
tenant association or forget it. Opening an organization from the list selects
the configured default account for its saved Entra tenant. An organization
without a tenant uses its configured PAT default when available. The automatic
selection applies to the opened tab. Use the desktop toolbar refresh to reload
the catalogue after CLI changes.

## Several mechanisms for one account

An Entra user account can register both Azure CLI and delegated browser
authentication without changing its account ID:

```text
ct account credential add-browser <account-id> --tenant <tenant-or-alias> --client-id <application-client-id>
ct account login azure <account-id> --source browser
ct account credential prefer <account-id> --source browser
ct az resource-group list --tenant <tenant-or-alias> --account admin --auth-source azure-cli
```

`account credential add-azure-cli <account-id> --tenant <tenant-or-alias>` adds
the CLI mechanism to an existing browser account. Registration checks the
account's tenant. Login verifies the authenticated Graph `/me` object ID against
the principal already recorded for the account; a different user is rejected and
the candidate session is cleaned up. An unverified JWT claim is not sufficient
identity proof. Each mechanism has its own credential generation and token cache.

Changing the preferred source does not provision it. Login is still required
before use. Workload identities represent application principals and cannot be
added to an interactive user account. PAT and Gitea accounts retain one source;
their service namespace remains independent of Entra bearer authentication.

## Source-specific provisioning

### Azure CLI

`account add azure-cli` records the tenant. `account login azure` establishes a login
in an account-owned, generation-specific `AZURE_CONFIG_DIR` beneath the CT
configuration directory. Two accounts in the same tenant have separate stores.
A separate ambient `az login` does not populate them.

Token acquisition is noninteractive and verifies the captured CLI identity.
It cannot run account-changing service commands or select another login.
Explicitly provisioned sessions can be reused noninteractively in scripts and
CI. Requests never trigger login, including when that session has expired or is
missing. Workload identity remains available for application-based pipelines.

### Delegated browser

```text
ct account add browser --name admin --tenant <tenant-or-alias> --client-id <application-client-id>
ct account login azure <account-id> --source browser
```

The explicit login performs authorization code + PKCE with a dynamic localhost
callback port. The account owns its refresh credential; resource-specific access
tokens remain in memory. Windows stores the refresh credential in Credential
Manager. Unix uses an account-owned file with owner-only permissions.

The localhost callback listens on IPv4 and, when available, IPv6. Idle browser
preconnections and unrelated requests do not consume the callback. Cancelling
the Entra login returns a cancellation error after verifying the response state;
it does not activate an account session. Permission denials remain distinct from
user cancellation. The browser acknowledgement is bounded so closing the tab
cannot prevent the CLI from returning and cleaning up failed provisioning.

Ordinary requests only redeem the captured refresh session. They never launch
another browser login or consult a tenant-wide PIM client setting. Refresh
rotation preserves the selected account; failed refresh does not switch users.
PIM activation uses the already selected delegated browser/Azure CLI account,
rather than acquiring a separate user identity.

`ct az pim setup` remains an app-registration discovery/permission-validation
tool. Supply the resulting client ID explicitly when registering a browser
account. Setup reports that registration command without writing tenant-wide client settings.

### Workload identity

```text
ct account add workload-identity --name automation --tenant <tenant-or-alias> --client-id <application-client-id> --assertion-file <path>
ct account login azure <account-id> --source workload-identity
```

The registration records an explicit absolute assertion-file location and
tenant/client identity. Login exchanges the configured assertion to verify that
identity before activating the registration. Session acquisition
reads the selected assertion once and exchanges it for each required audience;
SDK requests do not rediscover environment inputs. Pipelines own obtaining and
refreshing the assertion file before a new invocation.

The Entra application/service principal is the account's remote identity.
Its RBAC, Graph permissions, Azure DevOps membership, licensing, and permissions
must be configured independently. Selecting workload identity does not create
delegated user rights.

### Azure DevOps PAT

```text
ct account add azure-devops --name admin --org <organization-or-server-collection>
$pat | ct account login azure-devops <account-id>
ct az devops project list --org <organization-or-server-collection> --account admin --auth-source pat
```

Pipe the PAT into the login command. Tokens are not command-line arguments and
interactive echoed standard input is rejected. Each PAT is stored independently
under its account and generation, never in list/show output or request JSON.

PAT requests must remain within the registered organization/collection.
Admission checks the target before result reuse or credential transmission,
including supported API-area hosts. REST does not automatically follow redirects
that could bypass that target check. A PAT does not require an Entra tenant.

### Gitea

```text
ct account add gitea --name user --instance <instance-url> --login <tea-login-name> --configuration <tea-config-file>
ct account login gitea <account-id>
```

Supply a tea configuration containing exactly the selected login.
`account login gitea` validates its name and instance using tea's local login metadata
and captures the configuration as a credential. It does not query the service.
Later commands use a private temporary configuration snapshot through
`XDG_CONFIG_HOME`, select the captured login explicitly, and clear overriding
tea/Gitea environment settings. Changes to the original external file cannot
switch an admitted request's identity.

The last retained snapshot owner removes its temporary credential file. Gitea
result reuse remains disabled under the existing external-provider policy.

### BMC Helix

```text
ct account add helix --name support --username <username>
ct account login helix support --server <name>
ct account default helix set support --server <name>
ct account default helix clear --server <name>
```

Use the name of a tracked Helix server. Omitting `--server` during login selects
the configured default server. The login prompts for the password in the
terminal and saves a session for that account and server.

## Identity renewal, logout, and removal

```text
ct account logout profile <account-id>
ct account logout profile <account-id> --source browser
ct account logout helix <account-id> --server <name>
ct account logout all
ct account remove <account-id>
```

`logout profile` retires every registered source for the selected account.
Supply `--source` to retire one mechanism. `logout helix` retires the session
for one tracked server, using the configured default server if omitted.
`logout all` signs out every registered account while preserving the registrations
and configured defaults. These actions target credentials in Cloud Terrastodon's
own store. Removal retires all sources.
Removal also deletes the registration and any default referring to it; reusing
its alias produces a new account ID.

Automatic browser/CLI token renewal retains an admitted identity. Sign out first
or use `--reauthenticate` to replace an active Entra or Helix session. A later Entra login
must verify the same tenant-local user or application principal before publishing
a replacement session. PAT and Gitea replacements still require a new account
because their flows do not establish principal continuity. An old request ID
cannot silently select a different principal.

If Entra rejects a saved browser refresh credential (`invalid_grant`), explicitly
renew that mechanism before retrying the original command:

```text
ct account login azure <account-id> --source browser --reauthenticate
```

Browser token errors include numeric `AADSTS` codes and validated trace and
correlation IDs when Entra supplies them. These distinguish policy, consent,
expiration, and revocation failures; `invalid_grant` alone does not identify the
cause. Tokens and raw error descriptions are excluded from diagnostics. Requests
do not automatically prompt for a replacement identity after a refresh failure.

First-login/import generations are durably marked as provisioning before
credential writes. They cannot authorize requests. Retrying an interrupted
first attempt cleans that generation; retired generations retain their identifier
so cleanup errors can be retried.

Embedded applications first call `executor.retire_account(account_id, source)`;
`None` retires all sources. Owners holding the provider directly can use
`CredentialAuthenticationProvider::retire` with their shared cache and scope,
or `retire_source` for one mechanism. The account logout/remove CLI commands
already perform this step before durable cleanup.
It closes new admission, cancels optional work, drains admitted deferred work,
and invalidates affected authentication partitions before and after draining.
Only then should the owner remove durable credentials through the account store.
Retiring either Azure CLI or browser invalidates the shared cached results for
that account and tenant. Other credential registrations remain available on a
source-specific logout. Normal process exit and switching sources preserve
eligible cached results.

Already returned `Arc` values cannot be retracted. The cache root's exclusive
ownership coordinates independent cache users, but does not make credential-store
updates a cross-process transaction or instantly cancel another process's admitted
account work. Durable retirement prevents new invocations from reopening the
retired stored generation; account admission and retirement checks remain required.

## Explicit legacy import

```text
ct account import-legacy <new-account-id>
```

First register the intended source and scope. `--source` chooses a registered
mechanism; omission uses the preferred source. Import can adopt the previous
CT-owned Azure CLI tenant store, the matching old CT browser session, or the
legacy Azure DevOps PAT location. Ordinary startup never imports them. Browser
imports require the registered tenant and client to match. Gitea and workload
identity use the configuration supplied during registration through
`account login gitea` and `account login azure --source workload-identity`.
Entra imports verify the authenticated principal before activation. The earlier
single-credential draft account catalogue is not silently relocated or upgraded;
an incompatible catalogue fails decoding.

The former `ct az tenant login`, `logout`, and `set-auth-source` commands have
been removed. Tenant aliases remain separate from account aliases.

## Application-supplied providers

Applications can implement `AuthenticationProvider` and install it through
`App::authentication_provider` or `CloudTerrastodonExecutor::new`. That replaces
credential acquisition and admission for the existing authentication selections.
It does not register additional services in the built-in account catalogue:
account namespaces, credential registrations, and source selections are closed
Azure/Entra, Azure DevOps, and Gitea enums, and token audiences are Azure-specific.

`GiteaCommandSession` is currently part of the execution contract because both
the authentication implementation and Gitea SDK use its retained tea configuration.
Moving it into the SDK would introduce a dependency cycle. Supporting independent
service adapters would require separating common account identity, defaults,
admission, retirement, and cache partitioning from each service's registration
schema and credential/session capabilities. The current provider injection API
does not yet provide that extension mechanism.

## Verification

Offline Cargo tests cover account selection, immutable snapshots, partition
isolation, destination validation, and cooperative retirement with synthetic
data. They do not acquire production credentials. Operator-selected service
verification belongs to `ct test run <registry-pattern>`; `--clean` requests
normal cache invalidation before execution. Without it, successful cached reads
are not evidence of current live API compatibility.

See [authentication selections and execution](auth-execution-migration.md) for
the SDK contract and crate responsibilities.
