# Using Cloud Terrastodon mods

CT reads a packaged Windows executable's registration without starting it. Native management works even with no active mods. In a notebook, every stage needs an active version of its owner. This includes the shell utilities, help, and the management commands themselves.

## Add a build from the Mods page

Use the resource navigation to switch between **Mod list** and **Add mod**. Each tab keeps its own draft, checked rows and navigation history. The registered builds belong to the whole profile.

Choose **Add mod**. Click an executable in the searchable PATH table, enter its name or path, or use **Browse**. A bare name uses the first match on PATH. When several directories contain the same filename, click the exact path you want.

**Review build** reads the registration and verifies the declared runtime files. Check the provider, version and commands. Choose **Keep a managed copy** to isolate the files in a versioned directory, or **Track in place** to follow the original location. **Add build** checks the reviewed executable again and records it without granting permission.

During a managed add, the progress panel shows which file CT is checking or copying. Rates and remaining times restart for each phase. The file estimate counts completed files and can differ substantially from the byte estimate when one DLL is much larger than the others.

Click a mod name to search that build's operations, Things and CLI. Expand a row with its arrow to scroll through its registration in place. Use **Group by** on **Present** and check the group you want for a bulk action, or use **Add filter** and choose **Present** and **is true**. Multiple filters must all match. Filtering or collapsing a group clears hidden checks. The four status columns describe the build itself.

| Column | Meaning |
| --- | --- |
| Present | The executable and declared runtime files match. |
| Permitted | You approved this exact build. |
| Selected | CT remembers this version as your choice for the mod, even while the files are absent. |
| Active | The selected version is present, permitted and free of conflicts. Its commands are available in the shell, subject to operation permissions. |

For example, replacing a tracked executable can leave the old build selected but inactive. Restoring the exact files can make it active again. **Check for updates** looks for new builds at known locations and on PATH.

After rebuilding Cloud Terrastodon, open **Mods → Mod list** in the new build. Hover over **Update built-ins** to see which previously selected mods have replacements in the running executable. One click permits and activates those replacements together, even if the version number stayed the same. This applies across the whole profile regardless of table filters. Disabled mods, external providers and old permits stay unchanged. If any replacement conflicts or a selection changed since the list loaded, the entire update fails.

For a command conflict, the Mods page identifies both owners as `provider::mod` and shows the disputed name or alias. It lists up to eight matching paths per owner, with the Rust operation names for built-ins or input contracts for external commands when available. The error report includes the source location and any captured span trace. **Copy error** copies the report as plain text. Dismiss the report after resolving the conflict and retry the update.

Sort by **Added on** to compare builds with the same version number. The UTC timestamp records when CT first registered that exact mod build in this profile. Refreshing or adding the same registration again preserves it. Removing and adding it again starts a new registration.

On upgrade, CT discards undated registrations and their version permits and selections. It registers the current built-ins again without permission. Add any undated external builds again from their executables, then review and activate the versions you want. The migration leaves executable files in place.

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

## Speech and microphone calls

Run `teamy-transcriber help` or `transcriber microphone help` to inspect the registered commands locally. With the corresponding versions active, `teamy-tts say "hello"` returns the spoken text in an `Ok` result after successful playback. `teamy-transcriber microphone transcribe words` streams finalized utterances until cancellation. Supply `--duration-ms` for a timed capture.

Review the operation and arguments before approving a call. Configure TTS credentials with the provider. CT rejects inline key and token arguments for this build. If the shell reports unavailable output metadata for either command, check for updates and select the newly packaged build.

The timer beside **Cancel** measures the entire run, including model setup, microphone capture and final processing. An eight-second audio window can take longer than eight seconds to return.

Notebook approval defaults to one call in this cell. Choose the scope, call count, validity period and timeout before approving. Each operation gets its own budget. Reviewing or preparing a command does not spend a use. A dispatched operation spends a use even if it fails. Agent approval is a separate opt-in.

### Voice reply notebook

Open **Notebooks → Examples** and choose **Create copy** under **Voice reply**. Activate Shell, Ollama, Teamy Transcriber and Teamy TTS. Use an installation with a working speech model. Start a local server with `ollama server start` if needed. Pick an installed model from `ollama model list` and substitute its name in the draft cell.

Run each line in a separate cell. Speak a short question when you start the first one. Inspect the saved text before drafting and read the reply before approving playback.

```text
$heard = transcriber microphone transcribe words --duration-ms 8000
$heard
$reply = $heard | try | map --stable { $_ | ollama run ornith-1.5:9b --system "Answer in one short spoken sentence." }
$reply
$reply | select value | try | map --no-parallel { $_ | tts say }
```

The timed capture starts a separate microphone session. It leaves open Transcriber documents untouched. The draft cell sends each successful utterance to Ollama and preserves input order. Playback runs serially with the configured TTS backend. Each `try` halts processing on the first error in its input. Choose [Live voice](../crates/ui_egui/assets/live-voice.notebook.json) for continuous capture, concurrent replies and a pause before shutdown.

In a notebook, `ollama run` accepts a text pipeline or `--prompt` and returns the assistant's reply. In a terminal it also reads redirected standard input. An interactive terminal with no prompt opens chat.

Use `help list --short | rg ollama` to search the available commands. `rg` is an alias for `find`. Both filter lines or rows by literal text, ignoring case unless you use `--case-sensitive`. Use `select` to project fields.

## Versions and approvals

- `mod add --in-place` tracks a supplied location. The default copies the executable and its declared dependencies into a directory named by the executable digest. `mod discover` checks known sources and matching executable names on PATH. Discovered updates need separate approval.
- More than one version can be permitted. At most one version per mod ID can be selected. Missing or changed files suspend use. Restoring the exact files restores an existing selection unless revoked, removed or replaced.
- `mod deactivate` clears a selection. `mod revoke` also forgets the permit. `mod remove` forgets an external registration or an absent built-in version without deleting files. Deactivate built-ins from the running host instead. CT updates create new built-in identities that need fresh permits.
- A collision rejects the whole change. To replace an active owner, permit the replacement, then run `mod activate --replace OLD_KEY NEW_KEY`. In the UI, mark the existing selection for replacement and choose the permitted replacement.
- A version permit lets the shell resolve that provider. A composed mutation and a provider call each require their own affirmative operation approval. Review the canonical operation, target build and arguments. A composed `mod add` also requires the reviewed `--digest`. Direct native administration remains available for recovery.

## Navigate without executing

Paste a page expression into the address bar. For example, with the Azure mod active, use `ct az resource-group list | table --filter location=canadacentral --sort name --descending`. The account and tenant belong to the source. Search, filter, sort, grouping and `--reveal` by row ID belong to the table. Apply an edited address to create a history entry. Running the source is a separate action. A contributed destination is pinned to its owner and build. Its provider cannot supply arbitrary UI code.

## Build and verify locally

The CTMP contract crate has no GUI, Azure or Vox dependency. The separate Vox adapter uses local TeamDman/vox sources at `db3d7b4e`. Adjust the two local paths in [its manifest](../crates/ctmp_vox/Cargo.toml) for another checkout. Use the matching CT checkout for the companion path dependencies.

Only run [the packaging script](../tools/package-ctmp.ps1) on trusted, freshly linked build outputs. It runs the export hook on a copy and embeds the registry before signing. Pass the names of adjacent runtime DLLs as the dependencies. The resulting identity covers the executable and declared inventory. An inventory cannot establish what arbitrary native code might load or do. Only permit providers you trust.

The [verification script](../tools/test-ctmp.ps1) uses staged companion directories and fresh local profiles. With the repository's Windows Rust toolchain configured, run it from the CT checkout.

```powershell
./tools/test-ctmp.ps1 -Companions $companions -Scratch $scratch
```

## CTMP v3 runtime

The [rain gauge](../crates/ctmp/examples/rain_gauge.rs) demonstrates offline discovery. The [status provider](../crates/ctmp_vox/examples/status_provider.rs) serves `probe status` over private child-process pipes. Rebuild v1 and v2 providers for `PROTOCOL = 3`, then permit and activate the new digest.

CT trusts installed native binaries. SHA-256 checks and manifest pinning bind approval to the executable and declared dependencies. They provide no OS sandbox. CT locks the verified files and compares the generic Vox `CtmpService.describe` response byte for byte with the pinned registration before sending arguments.

The host's `ProviderDaemonPool` shares one daemon per mod key and activation generation across human sessions and agent chats. Each `CtmpClient.invoke` has independent authorization, expiry checks, stream ownership and control channels. A catalogue change or crash retires the connection and revokes its handles. Idle daemons drain after 30 seconds without calls or live handles.

A call carries a canonical path, typed JSON arguments, optional pipeline text and a streaming flag. CT checks payloads against the exported TypeGraph, including items, state updates, declared controls and summaries. Unknown fields and unmodeled proxies fail validation. Explicit ArbitraryJson and OpaqueBytes declarations allow open JSON and byte arrays respectively. Each call requires a terminal event and RPC acknowledgement. Use `stream pause ID` and `stream resume ID` with an owned stream whose producer advertises pause support.

The TTS local SDK patch expects a sibling `teamy-broker` checkout whose `sdk` sources match revision `80fc469`. It uses the same Facet dependencies as Vox to avoid linking incompatible Weavy releases.

The [live voice notebook](../crates/ui_egui/assets/live-voice.notebook.json) runs the microphone, drafting and playback as separate jobs. Choose an installed model and use headphones. Continue at the pause to request microphone cancellation. Already accepted utterances can still produce replies and playback. Check `job list` before assuming the whole chain has finished. Use Cancel on individual downstream cells to stop that work as well.

## Teamy Transcriber and playback

The Transcriber manifest must expose `recording show|start|stop|toggle`,
`document list|show`, `utterances`, `listen`, and `window list|show|focus|hide`.
Use `verify_transcriber_manifest` on the pinned descriptor to check these paths and their invocation contracts.
Use `utterances --after <timestamp>` or `--since <duration>` for an inclusive
cutoff. Add `--include-uncertain` to include possible matches. Live entries
have exact timestamps. The Markdown reader accepts a `# Document start: <RFC3339>`
heading and `## Chime: <RFC3339>` anchors with one utterance per line. Unknown
bounds stay open. Displayed chime times are UTC.

For supervised playback, declare the summary type `PlaybackInterruption` and
send `PlaybackState` updates when the device starts, pauses and resumes.
Report exact offsets only with alignment corrected for device buffering.
Otherwise report a completed sentence boundary or unknown progress.
Use headphones, OS acoustic echo cancellation (AEC), or hardware echo
suppression for barge-in. A client with voice activity detection (VAD)
can interrupt on `SpeechStarted` before receiving the full transcript.
