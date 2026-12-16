# Composable Shell I/O, Scoping, `tutor`, and Prompt Architecture Specification (Phase 2.2)

**Status:** Locked design spec (grilled + multi-model preflight audited on 2026-12-16)  
**Working branch:** `feature/ctmp`  
**Parent roadmap:** [feature-ctmp-stabilization-and-redesign.md](feature-ctmp-stabilization-and-redesign.md)  
**Depends on:** [authorization-engine-v2-spec.md](authorization-engine-v2-spec.md) (`LiveHandle`, `LiveHandleRegistry`, `ValueProvenance`, and `ShellRuleExpression` v2)

---

## 1. Purpose and locked design decisions

Phase 2.2 replaces bespoke repo file readers (`agent repo read`) and monolithic editable prompts with composable, explicit shell primitives, lexical variable scopes, close-on-drop handles, discoverable `tutor` guides, and versioned prompt management:

1. **Strict separation between top-level `repo` and infallible `get-path`:**
   - Promote `agent repo` to top-level `repo show [--name <alias>]`, `repo set <path> [--name <alias>]`, and `repo list` (removing bespoke `agent repo read` in favor of `open | read`).
   - Keep `get-path <AppDir>` **strictly for infallible platform directories** (`commands`, `imports`, `processed`, `temp`, `config`, `tenants`, `work-items`) so `AppDir::as_path_buf()` and `AppDir::ok_to_clean()` preserve their infallible invariants with zero duplicate repo lookup paths.
2. **Explicit absolute paths only on `open <path>` (zero magic CWD) + Windows confinement:**
   - `open <abs_path> [--mode read|write|append]` rejects relative paths immediately (with an inline error-driven recovery hint naming `path join` and `tutor files`).
   - Provide pure `path join <base> <segment>...` and ordinary shell variables so callers construct absolute paths explicitly (avoiding magic CWD state).
   - **Zero default agent auto-permits:** Agents always enter `Ask` on `open` unless granted a component-aware path rule or permit.
   - **Windows confinement invariants (from preflight audit):**
     - Normalize `\\?\` verbatim prefixes, drive-letter casing, case-insensitivity, 8.3 short names, and NTFS junctions into a canonical component-normalized path before matching path-ancestry rules (never raw byte-string prefix matching).
     - Verify opened file identity post-open (`by_handle_file_information` / `same-file` identity check against the authorized target, distinguishing new-file creation from existing-file access) to close canonicalize-then-open TOCTOU windows.
     - Treat Cloud Terrastodon's own authorization/config storage (`decision-log.ndjson`, rule catalog, approval store) as privileged infrastructure denied to generic file-write grants.
     - Require explicit `Write` right for truncation even on an append-capable handle; open read handles with `FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE` on Windows so reading does not lock files the user is editing, and write/append handles with explicit documented share modes.
3. **Lexical variable scopes (`scope push` / `scope pop`) and close-on-drop owning leases:**
   - Upgrade `ShellVariables` to a stack of lexical frames (`frames: Vec<ShellVariableFrame>`, non-empty root at depth 0), keeping `next_temporary` and `StreamIndex` session-scoped while variable bindings live per frame.
   - **No in-place `close $h` leaving a dangling closed variable:** File handles close deterministically on drop of their owning lease (`var unset <name>`, `scope pop`, block exit, or expression end). Because Phase 2.1 separates owning leases from non-owning `ShellToolResults` receipts (and `LiveHandleRegistry` holds `Weak` references), unsetting or popping a frame actually drops the final `Arc<File>` immediately.
   - **Runtime unwinding + static preparation analysis:** Both `scope push`/`scope pop` balance AND runtime error/cancellation paths inside `%` (`for-each`) / `map` / `if` pop their pushed child frames via RAII guards so handles never leak on failure. Static prepare-time analysis (`ShellScopeAnalyzer`) rejects unbalanced `scope pop`, unclosed `scope push`, and references to variables explicitly unset or scoped out earlier in the same expression.
   - Target motivating idiom (explicit variables + parallel scoped handles):
     ```text
     $repo_paths | % {
         scope push;
         var set base $_;
         $cargo_toml = open $(path join $(var show base) "Cargo.toml");
         $cargo_toml | read;
         scope pop
     }
     ```
     *(Both `$name = ...` and `var set name ...` bind into the top frame; `tutor shell` teaches one consistent canonical style for small local models.)*
   - Fix pre-existing variable operator bugs in the same slice: `var unset` planned `output_shape` (`bool` instead of `None`), consistent name trimming, and preserving `var set`/`unset` mutations executed inside `if { ... }` blocks onto the active frame.
4. **Lazy UTF-8 `FileTextIndex` inside `LiveFileHandle` + metadata/revision invalidation:**
   - `read` supports `--line <1-based> --count <N>` (default `1..=200`), `--char-start` / `--char-length`, and `--byte-offset` / `--byte-length [--as-utf8 | --raw]`.
   - Polymorphic `substring --start <N> [--length <M>]` handles both in-memory text and seekable `LiveFileHandle`s (bypasses text-only `project_text` gate when input implements `LiveFileHandle`) with identical Unicode scalar value semantics and cancellation checkpoints.
   - `LiveFileHandle` caches chunked `(byte_offset, char_offset, line_number)` checkpoints keyed by `(len, mtime, write_revision)` and resets lazily on change or after `write`. Document explicitly that stat-only `(len, mtime)` checks have OS timestamp granularity limits on coarse filesystems (FAT/network shares); callers needing cryptographic freshness can re-open or pass `--no-index-cache`.
5. **Thin built-in system prompt + customizable user prompt with independent revision dates & split-view UI:**
   - Binary embeds a thin default system prompt with a manually maintained `BUILT_IN_SYSTEM_PROMPT_UPDATED_AT` constant (decoupled from binary build timestamps).
   - Migrate `AgentPromptStore` from plain `system-prompt.txt` to versioned `SystemPromptSelection` JSON (`BuiltInDefault` vs. `Customized { text, updated_at, based_on_built_in_date }`), transparently migrating any existing `system-prompt.txt` on first load (`Customized` if it differs from built-in, `BuiltInDefault` if identical).
   - Split-view UI displays the read-only built-in prompt with its date beside the user's editable prompt with its date, highlighting clearly when active matches built-in, when customized, and when `BUILT_IN_SYSTEM_PROMPT_UPDATED_AT > based_on_built_in_date`.
6. **`tutor <Topic>` + error-driven recovery hints + CLI-controllable context usage & meter:**
   - Thin base prompt points to `tutor <Topic>` (`TutorTopic` Figue positional enum enumerated in `tutor --help`: `shell`, `pipes`, `core-commands`, `context-rewriting`, `files`, `search`, `capabilities`, `azure`, `notebooks`).
   - **Error-driven tutoring for small local models:** Parse/validation errors (relative paths in `open`, unknown Unix commands like `ls`/`grep`, invalid `where` syntax) include concise inline recovery hints naming the exact CT command and `tutor <topic>`.
   - CLI commands for context window usage (`agent chat context usage <CHAT_ID>`) and automatic meter setting (`agent chat context auto-meter <CHAT_ID> --enabled <true|false> [--threshold-percent <P>]`), governed by Authorization Engine v2 (usable by both human and agent). `context_window_tokens` explicitly reports Ollama's effective active `num_ctx` alongside model native max so the meter never misleads on smaller local `num_ctx` settings; passive meter defaults to threshold-triggered or off-by-default on tight local windows unless enabled.

---

## 2. Domain types and CLI contracts

All production types follow [AGENTS.md](../../AGENTS.md) (one type per file, Facet-only, `#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]` on persisted/wire records).

### 2.1 `repo` and `path` commands (`cloud_terrastodon_shell`)
- `repo show [--name <alias>]` → canonical `PathBuf` of CT checkout or named Git repo (error if unconfigured).
- `repo set <path> [--name <alias>]` → validates Git/CT root and persists location (governed by v2 authorization rules).
- `repo list` → `Vec<RepoLocationRecord>`.
- `path join <base> <segment>...` → pure normalized path builder preserving `ValueProvenance`.
- `agent repo show|set|read` retired cleanly once replaced.

### 2.2 `ShellVariables` lexical frame stack (`cloud_terrastodon_shell`)
```rust
pub struct ShellVariableFrame {
    pub values: BTreeMap<String, CliOutput>,
}

pub struct ShellVariables {
    frames: Vec<ShellVariableFrame>, // invariant: len >= 1 (frame 0 = root)
    next_temporary: u64,
    pub(crate) streams: crate::shell_stream::StreamIndex,
}
```
- `get(name)` searches top-to-bottom (`frames.iter().rev()`).
- `set(name, value)` inserts into the top frame only.
- `unset(name) -> bool` removes from the top frame (or reports unbound error via `var unset`).
- `push_scope()` / `pop_scope() -> Result<()>` (refuses popping depth 0; dropping a frame drops all owning leases in that frame immediately).
- `clone_for_child_scope()` clones non-handle values and creates non-owning views or explicit handle transfers per parallel-capture rules, pushing a fresh child frame popped by an RAII guard on both `Ok` and `Err`/cancel.
- `retain_stream_inputs` walks all active frames cleanly, preserving existing notebook variable snapshot tests (`shell_variables.rs:190-220`).

### 2.3 `LiveFileHandle`, `open`, `read`, `write`, and polymorphic `substring`
- `FileOpenMode`: `Read` (default) | `Write` | `Append`.
- `LiveFileHandle` implements Phase 2.1's `LiveHandle` trait (`ResourceKind::LiveFileHandle`, `LiveHandleId`, owning `Arc<LiveFileHandleInner>`, `Weak` entry in `LiveHandleRegistry`).
- `FileTextIndex` inside `LiveFileHandleInner` (`Mutex<FileTextIndex>`): chunked checkpoints `(byte_offset, char_offset, line_number)` invalidated whenever `(metadata.len(), metadata.modified(), write_revision)` changes.
- `open <abs_path> [--mode read|write|append]`:
  - Rejects relative paths (inline hint: `Use an absolute path, e.g. path join $(repo show) "Cargo.toml". Run 'tutor files' for examples.`).
  - Component-normalizes target path (stripping Windows `\\?\` verbatim prefix consistently, resolving symlinks/junctions), verifies it is not inside CT's privileged policy/log directory for generic writes, attaches `ResourceDescriptor` to `OperationAuthorizationDecisionRequest.resources`, evaluates Authorization Engine v2 (zero default agent auto-permits), opens the file, verifies post-open file identity, registers in `LiveHandleRegistry`, and returns an owning `CliOutput`.
- `read [--line <1-based> --count <N> | --char-start <N> [--char-length <M>] | --byte-offset <N> --byte-length <M> [--as-utf8 | --raw]] [--no-index-cache]`.
- `substring --start <N> [--length <M>]` works polymorphically on both in-memory text and `LiveFileHandle`, preserving `ValueProvenance` (including `Hidden`).
- `write [--text <str>] [--truncate]` requires `Write` right for `--truncate` (not `Append` alone), flushes, and increments `write_revision`.

### 2.4 Prompt versioning, `tutor <Topic>`, and context meter
```rust
pub const BUILT_IN_SYSTEM_PROMPT_UPDATED_AT: &str = "2026-12-16";

#[derive(Debug, Clone, PartialEq, Eq, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum SystemPromptSelection {
    BuiltInDefault,
    Customized {
        text: String,
        updated_at: jiff::Timestamp,
        based_on_built_in_date: String,
    },
}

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

---

## 3. Explicit state machines

### 3.1 `LiveFileHandle` and `FileTextIndex` lifecycle

```mermaid
stateDiagram-v2
    [*] --> ValidatingPath: open <abs_path> [--mode]
    ValidatingPath --> Rejected: Relative path (inline tutor hint) or privileged policy-dir write
    ValidatingPath --> Authorizing: Component-normalize path + attach ResourceDescriptor
    Authorizing --> Denied: Authorization Engine v2 denies
    Authorizing --> VerifyingOpen: Permitted -> open OS File with explicit share mode
    VerifyingOpen --> Failed: Post-open file identity mismatch (TOCTOU) or OS error
    VerifyingOpen --> OpenUnindexed: Identity verified -> register Weak entry in LiveHandleRegistry

    OpenUnindexed --> Indexed: read / substring populates lazy UTF-8 checkpoints
    Indexed --> Indexed: Subsequent read / substring matches (len, mtime, write_revision)
    Indexed --> IndexInvalidated: Metadata changed or write incremented revision (or --no-index-cache)
    IndexInvalidated --> Indexed: Rebuild affected checkpoints lazily

    OpenUnindexed --> ClosedOnDrop: Last owning lease dropped (var unset / scope pop / block exit)
    Indexed --> ClosedOnDrop: Last owning lease dropped
    OpenUnindexed --> Revoked: LiveHandleRegistry revoke -> close OS File immediately
    Indexed --> Revoked: LiveHandleRegistry revoke -> close OS File immediately

    Revoked --> [*]
    ClosedOnDrop --> [*]
    Denied --> [*]
    Rejected --> [*]
    Failed --> [*]
```

### 3.2 Lexical variable scope & RAII unwinding

```mermaid
stateDiagram-v2
    [*] --> RootFrame: depth = 0
    RootFrame --> NestedFrame: scope push or parallel %/map/if child frame (depth += 1)
    NestedFrame --> NestedFrame: scope push / var set / var unset (top frame only)
    NestedFrame --> RootFrame: scope pop or RAII unwind on Err/Cancel (drops frame owning leases)
    NestedFrame --> NestedFrame: scope pop or RAII unwind (depth -= 1, drops frame owning leases)

    RootFrame --> PrepareError: Static ShellScopeAnalyzer catches depth-0 pop or post-unset/post-pop ref
    NestedFrame --> PrepareError: Static ShellScopeAnalyzer catches unclosed push or post-unset ref
    PrepareError --> [*]
```

### 3.3 Built-in vs. user system prompt state machine

```mermaid
stateDiagram-v2
    [*] --> BuiltInDefault: Fresh install or migrated identical system-prompt.txt
    BuiltInDefault --> BuiltInDefault: Binary updates BUILT_IN_SYSTEM_PROMPT_UPDATED_AT (tracks automatically)
    BuiltInDefault --> CustomizedUpToDate: User saves edited prompt (records updated_at + based_on_built_in_date)
    CustomizedUpToDate --> CustomizedBuiltInNewer: Binary bumps BUILT_IN_SYSTEM_PROMPT_UPDATED_AT > based_on_built_in_date
    CustomizedBuiltInNewer --> CustomizedUpToDate: User saves after reviewing split view
    CustomizedUpToDate --> BuiltInDefault: User resets to built-in default
    CustomizedBuiltInNewer --> BuiltInDefault: User resets to built-in default
```

---

## 4. Verification gates

- `open` rejects relative paths (with recovery hints), normalizes Windows `\\?\` / case / junctions, verifies post-open file identity, blocks generic writes to CT's policy/log directory, and always enters `Ask` for agents without an explicit path grant.
- `scope push`/`scope pop` + `var unset` + RAII unwinding on mid-body errors close OS file handles deterministically (verified via Windows exclusive-delete/rename check on temp files even after tool-result receipt capture!).
- `read` and polymorphic `substring` match in-memory `substring` character-for-character on multi-byte UTF-8 (`🌱é\n`), invalidate on external edits / `write`, and respect `CancellationScope` + `LiveHandleRegistry::revoke`.
- `tutor --help` and `get-path --help` enumerate all variants via `teamy-figue`; `AgentPromptStore` migrates legacy `system-prompt.txt` losslessly; split-view UI flags `CustomizedBuiltInNewer`.
- `./check-all.ps1` exits 0 cleanly.
