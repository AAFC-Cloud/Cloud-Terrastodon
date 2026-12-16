# Composable Shell I/O, Scoping, `tutor`, and Prompt Architecture Specification (Phase 2.2)

**Status:** Approved design spec (grill complete 2026-12-16; ready for implementation)  
**Working branch:** `feature/ctmp`  
**Parent roadmap:** [feature-ctmp-stabilization-and-redesign.md](feature-ctmp-stabilization-and-redesign.md)  
**Depends on:** [authorization-engine-v2-spec.md](authorization-engine-v2-spec.md) (Phase 2.1 Level 1 `LiveHandleRegistry`, `ShellRuleExpression` v2, and `ValueProvenance`)

---

## 1. Purpose and confirmed design decisions

Phase 2.2 replaces bespoke one-off repo file readers (`agent repo read`) and monolithic user-edited prompts with composable, explicit shell primitives and clean upgradeable prompt/tutorial tooling:

1. **Top-level `repo` + clean `get-path` separation:**
   - Promote `agent repo` to top-level `repo show`, `repo set`, and `repo list` (removing bespoke `agent repo read` in favor of `open | read`).
   - Keep `get-path <dir>` for infallible `AppDir` application directories (`commands`, `imports`, `processed`, `temp`, `config`, `tenants`, `work-items`) plus optional fallible repo checkout lookup (returning a clear error when no checkout is configured on the current machine).
2. **Explicit absolute paths only on `open <path>` (zero magic CWD):**
   - `open <path> [--mode read|write|append]` requires an absolute path (canonicalized before rule evaluation so symlinks and `..` cannot escape).
   - Provide explicit `path join` (and related pure path helpers) plus non-magic shell variables so callers construct absolute paths explicitly (e.g., setting a regular `cwd` variable inside a scope).
   - **Zero default agent auto-permits:** Agents always enter `Ask` on `open` unless the human grants a path-prefix rule or permit via Authorization Engine v2 (Phase 2.1).
3. **Lexical variable scopes (`scope push` / `scope pop`) and close-on-drop handles (no dangling closed-handle variables):**
   - Upgrade `ShellVariables` to a stack of lexical frames (`scope push` / `scope pop`, plus automatic child frame isolation for parallel `map`/`for-each` bodies).
   - **No in-place `close $h` command that leaves `$h` bound to a closed handle:** File handles close deterministically on drop—when a pipeline ends without storing the handle, when `var unset <name>` removes the binding, or when `scope pop` / block exit tears down the frame. Static preparation analysis flags any subsequent reference to an unset or out-of-scope variable before execution.
   - Out-of-band human revocation in Permissions UI (`LiveHandleRegistry::revoke` from Phase 2.1) remains the administrative kill switch for active handles.
4. **Lazy line/char offset index inside `LiveFileHandle` + automatic external-change invalidation:**
   - `read` supports `--lines` (default bounded slice, e.g. 1..=200), `--chars`, and `--bytes`.
   - Polymorphic `substring --start N [--length M]` operates identically (Unicode scalar values) on both in-memory text and seekable `LiveFileHandle`s without splitting multi-byte UTF-8 codepoints.
   - `LiveFileHandle` caches a lazy chunked line/char offset index keyed by file length, mtime, and internal write revision. Any external file modification (length/mtime mismatch) or write through the handle invalidates and rebuilds affected index chunks automatically—never silently returning stale slices.
5. **Thin built-in system prompt + customizable user prompt with independent revision dates and split-view UX:**
   - Binary embeds a thin default system prompt with its own explicitly maintained `BUILT_IN_SYSTEM_PROMPT_UPDATED_AT` date (decoupled from binary build timestamps so ordinary CT releases do not bump the prompt date).
   - User-configured prompt stores its own `user_updated_at` date and explicit match/divergence state against the built-in default (highlighting when active == built-in, when customized, and when the built-in prompt is newer than the user's customization).
   - Desktop UI renders a split view showing the read-only built-in default alongside the user's editable prompt, displaying both dates clearly.
6. **`tutor <Topic>` + CLI-controllable context usage & auto-meter:**
   - Thin base prompt instructs the agent to consult `tutor <Topic>`, where `TutorTopic` is a Figue-reflected positional enum enumerated directly in `tutor --help` (covering `shell`, `pipes`, `context-rewriting`, `core-commands`, `files`, `search`, `capabilities`, `azure`, `notebooks`, etc.).
   - Provide a CLI command for querying context window usage and limit information, plus a CLI command for toggling/setting whether the agent is automatically informed of context window usage per turn (usable by both human and agent, governed by Authorization Engine v2 rules).

### Explicit non-goals for Phase 2.2
- Do **not** add shell globbing, ambient process CWD mutation (`cd`), or OS shell escaping/redirection.
- Do **not** introduce full string-interpolation syntax beyond existing command substitution / `path join` unless needed cleanly; nicer string interpolation can follow later.
- Do **not** publish `teamy-figue 6.0.0-rc.11` yet; keep local `[patch.crates-io]` until Track 2 specs settle.

---

## 2. Domain types and CLI contracts

All production types follow [AGENTS.md](../../AGENTS.md) (one type per file, Facet-only, no `Options` bags, `register_thing!`, `#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]`).

### 2.1 `repo`, `get-path`, and `path` commands

| Command | Crate | Contract |
| --- | --- | --- |
| `repo show [--name <alias>]` | `cloud_terrastodon_shell` (top-level CLI + shell) | Returns canonical `PathBuf` of the configured CT checkout (default) or named Git repo; fails clearly if unconfigured. |
| `repo set <path> [--name <alias>]` | `cloud_terrastodon_shell` | Validates Git root (or CT workspace root when `--name` omitted) and persists location. Governed by v2 rules (default: human-only unless granted). |
| `repo list` | `cloud_terrastodon_shell` | Lists configured checkout + named Git repo locations as typed records (`RepoLocationRecord`). |
| `get-path <dir>` | `cloud_terrastodon_entrypoint` / `cloud_terrastodon_pathing` | Keeps infallible `AppDir` variants (`commands`, `imports`, `processed`, `temp`, `config`, `tenants`, `work-items`) and adds fallible `repo` resolution delegating to the configured checkout store (failing cleanly when unconfigured). All variants remain enumerated in `get-path --help` via `teamy-figue`. |
| `path join <base> <segment>...` | `cloud_terrastodon_shell` | Pure path helper joining a base path (positional or piped) with one or more segments and returning a normalized path value (preserving `ValueProvenance`). |

`agent repo show|set|read` is removed once top-level `repo` and `open | read` replace it (no compatibility shims per repository conventions).

---

### 2.2 Lexical scopes in `ShellVariables` (`scope push` / `scope pop`)

```rust
/// One lexical variable frame inside `ShellVariables`.
pub struct ShellVariableFrame {
    pub values: BTreeMap<String, CliOutput>,
}

/// Lexical stack of named, typed values owned by a shell session.
/// Dropping or popping a frame drops all `CliOutput` bindings in that frame,
/// closing any `LiveFileHandle` or `ShellStreamHandle` whose last `Arc` ends.
pub struct ShellVariables {
    frames: Vec<ShellVariableFrame>, // invariant: non-empty (frame 0 = root)
    next_temporary: u64,
    pub(crate) streams: crate::shell_stream::StreamIndex,
}
```

- **Lookup (`get`):** Searches top frame down to root frame (`frames.iter().rev()`).
- **Assignment (`var set <name>` / `$name = ...`):** Binds in the **current top frame** (shadowing outer frames without mutating them, so parallel/nested scopes stay isolated).
- **`var unset <name>`:** Removes `<name>` from the current frame (returning an error if unbound in the active scope); if `<name>` held the last `Arc<LiveFileHandleInner>`, the OS file closes immediately.
- **`scope push`:** Pushes a fresh empty `ShellVariableFrame`.
- **`scope pop`:** Pops and drops the top `ShellVariableFrame` (rejecting attempts to pop the root frame at depth 0).
- **Static prepare-time variable analysis (`ShellScopeAnalyzer`):**
  - Walks prepared statements/blocks tracking frame depth and defined/unset variable names (including `scope push` / `scope pop` balance and `var unset`).
  - Rejects unbalanced `scope pop`, dangling unclosed `scope push` inside a single expression block, or references to variables explicitly unset or scoped out earlier in the same expression before execution starts.
- **Parallel block isolation & explicit idioms:** `map` / `for-each` (`%`) iterations receive an isolated child snapshot with their own pushed frame (`$_` and local bindings drop at iteration end), guaranteeing handles opened inside an iteration close automatically on every exit path (including errors and cancellation). Target motivating pattern (explicit over implicit):
  ```text
  $repo_paths | % {
      scope push;
      var set cwd $_;
      $cargo_toml_file_handle = open $(path join $(var show cwd) "Cargo.toml");
      $cargo_toml_file_handle | read;
      scope pop
  }
  ```
- **Existing variable-operator bugs fixed in Slice `2.2a`:** Fix `var unset` planned `output_shape` (`bool` instead of `None`), enforce consistent variable name trimming across `set`/`show`/`unset`/`rename`, and persist `var set`/`unset` mutations executed inside `if { ... }` blocks onto the active frame rather than dropping them on notebook completion.

---

### 2.3 `LiveFileHandle`, `open`, `read`, `write`, and polymorphic `substring`

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum FileOpenMode {
    #[default]
    Read,
    Write,
    Append,
}
```

#### `LiveFileHandle` (Level 1 capability in `CliOutput`)
- Minted by `open <abs_path> [--mode read|write|append]`:
  1. Rejects relative paths immediately with a clear diagnostic pointing to `path join` / absolute paths.
  2. Canonicalizes parent/target path before authorization so `..` and symlinks resolve to the true target path.
  3. Attaches a `ResourceDescriptor { kind: ResourceKind::LiveFileHandle, id: canonical_path, owner: caller, rights: mode.rights(), label: Some(canonical_path), .. }` onto `OperationAuthorizationDecisionRequest.resources`.
  4. Evaluates Authorization Engine v2 (zero default agent auto-permits; agents always prompt unless a human granted a path-prefix rule or permit).
  5. Opens the OS `std::fs::File`, registers it in `LiveHandleRegistry`, and returns `CliOutput::new(LiveFileHandle)` carrying `ValueProvenance` (`OperationOutput { operation: "open", .. }`).
- **Lazy UTF-8 line/char offset index (`FileTextIndex`):**
  - Stored behind an internal `Mutex<FileTextIndex>` inside `LiveFileHandleInner`:
    - `observed_len: u64`, `observed_mtime: Option<SystemTime>`, `write_revision: u64`
    - Chunked checkpoint table (e.g. every 64 KiB or 256 lines): `(byte_offset, char_offset, line_number)`
  - Before any `read` or `substring` slice:
    1. Check `LiveHandleRegistry` revocation flag (fails closed immediately if revoked).
    2. Stat the open file handle (`metadata()` -> `len`, `modified()`). If `(len, mtime, write_revision)` differs from cached state, reset the index cleanly and rescan only up to the requested boundary.
    3. Use the nearest checkpoint `<= target` to seek directly via `SeekFrom::Start(checkpoint.byte_offset)`, scan forward with `cancellation.bail_if_cancelled()` checkpoints, and validate UTF-8 boundaries cleanly.

#### Composable I/O commands
- **`read`** (consumes `LiveFileHandle` from `pipeline_input`):
  - Mutually exclusive addressing flags (or default bounded line mode):
    - `--line <1-based> --count <N>` (default: `--line 1 --count 200`; returns numbered or structured text slice with `eof: bool`, `total_returned`, and handle provenance).
    - `--char-start <N> [--char-length <M>]` (Unicode scalar values, using `FileTextIndex`).
    - `--byte-offset <N> --byte-length <M> [--as-utf8 | --raw]` (O(1) seek; `--as-utf8` validates UTF-8 boundaries and reports a clear error if a slice splits a codepoint).
- **`substring --start <N> [--length <M>]`** (polymorphic on `pipeline_input`):
  - If `pipeline_input` is in-memory text (`Peek::as_str()` / `project_text`): existing Unicode scalar value slicing.
  - If `pipeline_input` is a `LiveFileHandle`: delegates to `LiveFileHandle::read_chars(start, length, cancellation)` using `FileTextIndex` — identical Unicode scalar value semantics on both strings and files!
  - Preserves `ValueProvenance` (including `Hidden` taint propagation from Phase 2.1).
- **`write [--text <str>] [--truncate]`** (consumes a `Write`/`Append`-capable `LiveFileHandle` from `pipeline_input` or explicit handle binding, authorized via `built-in:agent-live-handle-access` requiring `Write`/`Append` right):
  - Writes UTF-8 text or piped payload through the open handle, flushes, increments `write_revision` (invalidating `FileTextIndex`), and returns a typed write receipt (`bytes_written`, `path`).

---

### 2.4 Prompt architecture, revision tracking, `tutor <Topic>`, and context-meter CLI

#### Built-in vs. user system prompt contract
```rust
/// Maintained manually whenever `AGENT_CHAT_SYSTEM_PROMPT_TEMPLATE` changes.
/// Never derived from build timestamps.
pub const BUILT_IN_SYSTEM_PROMPT_UPDATED_AT: &str = "2026-12-16";

#[derive(Debug, Clone, PartialEq, Eq, Facet)]
pub enum SystemPromptSelection {
    /// Active prompt tracks the binary's current built-in default directly.
    BuiltInDefault,
    /// User saved a customized prompt text on `updated_at`, snapshotting which
    /// built-in revision they branched from so CT can flag newer built-in updates.
    Customized {
        text: String,
        updated_at: jiff::Timestamp,
        based_on_built_in_date: String,
    },
}
```

- **UI (Settings / Agent Chat Prompt view):**
  - Clear status banner: `Using built-in default (updated 2026-12-16)` vs. `Customized (updated <user date>; built-in updated 2026-12-16)` + callout badge only when `BUILT_IN_SYSTEM_PROMPT_UPDATED_AT > based_on_built_in_date` (*"Built-in prompt updated since your customization"*).
  - Split view: left pane = read-only built-in default prompt with its date; right pane = active/editable user prompt with its date, `Save`, and `Reset to built-in default`.
- **Thin built-in system prompt:**
  - Keeps only the hard shell contract (no Bash/PowerShell, explicit identity flags, absolute paths for `open`, `[[tool-result:#N]]` for hidden results, `tutor` discovery) and directs the agent to run `tutor <topic>` (or `tutor --help`) when working with unfamiliar areas.

#### `tutor <Topic>` command
```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum TutorTopic {
    Shell,
    Pipes,
    CoreCommands,
    ContextRewriting,
    Files,
    Search,
    Capabilities,
    Azure,
    Notebooks,
}
```
- `TutorArgs` takes `#[facet(figue::positional)] pub topic: Option<TutorTopic>`.
- Because `teamy-figue` enumerates positional enum variants in `--help`, `tutor --help` lists every accepted topic automatically; running `tutor` with no topic returns a structured table of topics + one-line summaries; running `tutor <topic>` returns the focused guide for that topic (auto-permitted as a pure read-only built-in command).

#### Context window usage & automatic meter CLI
- **Query command:** `agent chat context usage <CHAT_ID>` (or `agent chat limits show <CHAT_ID>` extended with live usage: `used_tokens`, `context_window_tokens`, `remaining_tokens`, `auto_inform_context_usage`, `hidden_result_count`, `share_limit_tokens`).
- **Setting command:** `agent chat context auto-meter <CHAT_ID> --enabled <true|false>` (and optional `--every-turns <N>` or `--threshold-percent <P>`).
  - Usable by both humans and agents, governed by Authorization Engine v2 (`built-in:agent-chat-owner-scope` lets an agent configure only its own chat if permitted by policy/profile, or asks the human otherwise).
  - When enabled, `ChatDriver` appends a compact single-line passive meter note to each turn (e.g., `[context: 18,420 / 262,144 tokens (7.0%) · 1 hidden result]`).

---

## 3. Explicit state machines

### 3.1 `LiveFileHandle` and `FileTextIndex` lifecycle

```mermaid
stateDiagram-v2
    [*] --> Opening: open <abs_path> [--mode]
    Opening --> Rejected: Relative path or missing target
    Opening --> AwaitingAuth: Canonicalize path + attach ResourceDescriptor
    AwaitingAuth --> Denied: Authorization Engine v2 denies
    AwaitingAuth --> OpenUnindexed: Permitted -> open OS File & register LiveHandleRegistry

    OpenUnindexed --> Indexed: read / substring builds lazy checkpoints up to requested offset
    Indexed --> Indexed: Subsequent read / substring hits metadata match & checkpoints
    Indexed --> IndexInvalidated: Stat (len, mtime) changed externally OR write incremented revision
    IndexInvalidated --> Indexed: Rebuild affected checkpoints lazily on next read / substring

    OpenUnindexed --> ClosedOnDrop: var unset / scope pop / pipeline end drops last Arc
    Indexed --> ClosedOnDrop: var unset / scope pop / pipeline end drops last Arc
    OpenUnindexed --> Revoked: Human revokes handle in LiveHandleRegistry -> close OS File
    Indexed --> Revoked: Human revokes handle in LiveHandleRegistry -> close OS File

    Revoked --> [*]
    ClosedOnDrop --> [*]
    Denied --> [*]
    Rejected --> [*]
```

### 3.2 Lexical variable scope & static handle-lifetime analysis

```mermaid
stateDiagram-v2
    [*] --> RootFrame: depth = 0
    RootFrame --> NestedFrame: scope push (depth += 1)
    NestedFrame --> NestedFrame: scope push / var set / var unset (top frame only)
    NestedFrame --> RootFrame: scope pop back to depth 0 (drops all frame bindings & closes handles)
    NestedFrame --> NestedFrame: scope pop (depth -= 1, drops popped frame bindings & closes handles)

    RootFrame --> PrepareError: scope pop at depth 0 OR use of unset/out-of-scope variable
    NestedFrame --> PrepareError: Expression ends with unpopped scope OR use of unset variable
    PrepareError --> [*]
```

### 3.3 Built-in vs. user system prompt state machine

```mermaid
stateDiagram-v2
    [*] --> BuiltInDefault: Fresh install or after Reset
    BuiltInDefault --> BuiltInDefault: New binary ships updated prompt (active tracks built-in automatically)
    BuiltInDefault --> CustomizedUpToDate: User saves edited prompt (records user_updated_at & based_on_built_in_date)

    CustomizedUpToDate --> CustomizedUpToDate: User edits again (updates user_updated_at)
    CustomizedUpToDate --> CustomizedBuiltInNewer: New binary bumps BUILT_IN_SYSTEM_PROMPT_UPDATED_AT > based_on_built_in_date
    CustomizedBuiltInNewer --> CustomizedUpToDate: User saves after reviewing split diff (advances based_on_built_in_date)

    CustomizedUpToDate --> BuiltInDefault: User clicks Reset to built-in default
    CustomizedBuiltInNewer --> BuiltInDefault: User clicks Reset to built-in default
```

---

## 4. Phased implementation slices (for execution after all Track 2 specs are complete)

1. **Slice 2.2a — `ShellVariables` lexical scope stack + `scope push`/`pop` + static prepare-time scope/unset checks (`cloud_terrastodon_shell`).**
2. **Slice 2.2b — Top-level `repo show|set|list`, fallible `get-path repo`, pure `path join`, and retirement of `agent repo read` (`cloud_terrastodon_pathing`, `cloud_terrastodon_shell`, `cloud_terrastodon_entrypoint`).**
3. **Slice 2.2c — `LiveFileHandle` (with `FileTextIndex` + metadata/revision invalidation), `open`, `read`, `write`, and polymorphic `substring` wired to Authorization Engine v2 with zero default agent auto-permits (`cloud_terrastodon_shell`).**
4. **Slice 2.2d — `tutor <Topic>` (Figue positional enum), thin built-in system prompt + `SystemPromptSelection` dates + split-view prompt editor UI, and context-usage / `auto-meter` CLI + `ChatDriver` integration (`cloud_terrastodon_shell`, `cloud_terrastodon_ui_egui`).**

---

## 5. Verification gates

- `open` rejects relative paths and `..`/symlink escapes; agents always enter `Ask` without an explicit path rule/permit.
- `scope push` / `scope pop` isolate parallel `map` iterations; popping a scope or running `var unset` closes OS file handles immediately (verified via Windows exclusive-delete/rename check on temporary files), and prepare-time static analysis rejects post-unset / post-pop variable references.
- `LiveFileHandle` + `read` + polymorphic `substring` match in-memory `substring` character-for-character on multi-byte UTF-8 (`🌱é\n`), invalidate cleanly when modified externally or via `write`, and respect `CancellationScope` + `LiveHandleRegistry::revoke`.
- `tutor --help` and `get-path --help` enumerate every variant automatically via `teamy-figue`.
- System prompt split view distinguishes `BuiltInDefault`, `CustomizedUpToDate`, and `CustomizedBuiltInNewer` across binary prompt date bumps without tying dates to compile timestamps.
- `./check-all.ps1` exits 0 cleanly.
