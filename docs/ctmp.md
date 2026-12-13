# Using Cloud Terrastodon mods

CT reads a packaged Windows executable's registration without starting it. Native management works even with no active mods. In a notebook, every stage needs an active version of its owner. This includes the shell utilities, help, and the management commands themselves.

## Add a build from the Mods page

Choose **Add mod**. Click an executable in the searchable PATH table, enter its name or path, or use **Browse**. A bare name uses the first match on PATH. When several directories contain the same filename, click the exact path you want.

**Review build** reads the registration and verifies the declared runtime files. Check the provider, version and commands. Choose **Keep a managed copy** to isolate the files in a versioned directory, or **Track in place** to follow the original location. **Add build** checks the reviewed executable again and records it without granting permission.

Expand a row with its arrow to inspect the build and registration. The checkboxes mark rows for bulk actions. The four status columns describe the build itself.

| Column | Meaning |
| --- | --- |
| Present | The executable and declared runtime files match. |
| Permitted | You approved this exact build. |
| Selected | CT remembers this version as your choice for the mod, even while the files are absent. |
| Active | The selected version is present, permitted and free of conflicts. Its commands are available in the shell, subject to operation permissions. |

For example, replacing a tracked executable can leave the old build selected but inactive. Restoring the exact files can make it active again. **Check for updates** looks for new builds at known locations and on PATH.

## Try it in an isolated profile

Use a fresh PowerShell session and set `$ct` to the built `cloud_terrastodon.exe`. Set `$companions` to the parent of the two packaged directories. The commands below register managed copies of the two companions, including their declared DLLs.

```powershell
$env:CLOUD_TERRASTODON_PROFILE = Join-Path $env:TEMP ("ctmp-" + [guid]::NewGuid())
$env:CTMP_HOME = Join-Path $env:CLOUD_TERRASTODON_PROFILE 'mods'
& $ct mod list
& $ct mod add (Join-Path $companions 'teamy-tts/teamy-tts.exe')
& $ct mod add (Join-Path $companions 'teamy-transcriber/teamy-transcriber.exe')
& $ct mod list
```

Review the exact version keys in **Mods**, or use `mod inspect` with a key from `mod list`. Choose the shell and the two companion versions. Use Ctrl to toggle rows or Shift to extend the selection. **Permit and activate** applies the set together. The same native CLI action takes the three reviewed keys as individual arguments.

```powershell
& $ct mod permit --activate $shellKey $ttsKey $transcriberKey
& $ct shell 'help list --short'
& $ct shell 'transcriber model show | select exists | shape'
& $ct shell 'tts model show glados | select sample_rate_hz | shape'
```

The last two cells describe a Boolean and an unsigned 32-bit integer. Swapping the field names fails static validation. Each companion exports its CLI inventory. During migration, leaves with unavailable output metadata still appear in help and cannot produce a valid typed pipeline.

## Versions and approvals

- `mod add --in-place` tracks a supplied location. The default copies the executable and its declared dependencies into a directory named by the executable digest. `mod discover` checks known sources and matching executable names on PATH. Discovered updates need separate approval.
- More than one version can be permitted. At most one version per mod ID can be selected. Missing or changed files suspend use. Restoring the exact files restores an existing selection unless revoked, removed or replaced.
- `mod deactivate` clears a selection. `mod revoke` also forgets the permit. `mod remove` forgets an external registration without deleting files. CT updates create new built-in identities that need fresh permits.
- A collision rejects the whole change. To replace an active owner, permit the replacement, then run `mod activate --replace OLD_KEY NEW_KEY`. In the UI, mark the existing selection for replacement and choose the permitted replacement.
- A version permit lets the shell resolve that provider. A composed mutation and a Vox call each require their own affirmative operation approval. Review the canonical operation, target build and arguments. A composed `mod add` also requires the reviewed `--digest`. Direct native administration remains available for recovery.

## Navigate without executing

Paste a page expression into the address bar. For example, with the Azure mod active, use `ct az resource-group list | table --filter location=canadacentral --sort name --descending`. The account and tenant belong to the source. Search, filter, sort, grouping and `--reveal` by row ID belong to the table. Apply an edited address to create a history entry. Running the source is a separate action. A contributed destination is pinned to its owner and build. Its provider cannot supply arbitrary UI code.

## Build and verify locally

The CTMP contract crate has no GUI, Azure or Vox dependency. The separate Vox adapter uses local TeamDman/vox sources at `db3d7b4e`. Adjust the two local paths in [its manifest](../crates/ctmp_vox/Cargo.toml) for another checkout. Use the matching CT checkout for the companion path dependencies.

Only run [the packaging script](../tools/package-ctmp.ps1) on trusted, freshly linked build outputs. It runs the export hook on a copy and embeds the registry before signing. Pass the names of adjacent runtime DLLs as the dependencies. The resulting identity covers the executable and declared inventory. An inventory cannot establish what arbitrary native code might load or do. Only permit providers you trust.

The [verification script](../tools/test-ctmp.ps1) uses staged companion directories and fresh local profiles. With the repository's Windows Rust toolchain configured, run it from the CT checkout.

```powershell
./tools/test-ctmp.ps1 -Companions $companions -Scratch $scratch
```

The [rain gauge](../crates/ctmp/examples/rain_gauge.rs) tests offline discovery, custom Things and navigation. The [status provider](../crates/ctmp_vox/examples/status_provider.rs) tests the first supported runtime operation, `probe status`. It runs over private child-process pipes. The transport checks an exact registration, accepts the read-only status contract, and returns a typed value. Other companion calls, arbitrary remote computation and streaming are outside this runtime proof. See the [implementation plan](ctmp-implementation-plan.md) for evidence and scope.
