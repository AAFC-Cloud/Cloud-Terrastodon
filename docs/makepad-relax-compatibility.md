# Makepad Relax compatibility

Cloud Terrastodon passes `relax check`, `relax run --allow-c` (with default features including `mimalloc`, `blake3`, and `teamy-embed-resource`), and `relax test --allow-c` on Windows x86_64 MSVC using default Relax settings (`RELAX_CTFE=1` and streaming build scripts enabled), without source workarounds in Cloud Terrastodon.

Compatibility requires the 14 upstream fixes in [makepad/makepad#1623](https://github.com/makepad/makepad/pull/1623) (rebased onto `makepad/makepad` `work` at `60cda94fd`, head `TeamDman:fix/relax-rust2024-ctfe-and-windows-fixes` at `7f42bfd7f`). The current MSVC workspace measurements below were captured on 2026-12-23 against `feature/ctmp` (`21ac65b4`) with `rustc 1.100.0 (0ef1bc386 2026-11-09)` on Windows x86_64 MSVC.

For Cargo release-build timing and binary-size work, see [build-performance.md](build-performance.md).

## Building and running Relax

Build the `relax` runner from a Makepad checkout that contains PR #1623. Always use `--release`; debug builds of Relax are too slow for workspace-scale checks.

```pwsh
cargo build --manifest-path <makepad-repo>\Cargo.toml --release -p relax-runner --bin relax
```

Run checks and unit tests from the Cloud Terrastodon workspace root. Relax reads its bundled `std` directly from the Makepad checkout that built the binary.

```pwsh
# Type- and borrow-check the full workspace binary or a single crate
<makepad-repo>\target\release\relax.exe check cloud_terrastodon
<makepad-repo>\target\release\relax.exe check cloud_terrastodon_azure_types

# Run unit tests (pass --allow-c for crates that transitively depend on native build scripts)
<makepad-repo>\target\release\relax.exe test cloud_terrastodon_registry --lib
<makepad-repo>\target\release\relax.exe test --allow-c cloud_terrastodon_azure_types --lib
<makepad-repo>\target\release\relax.exe test --allow-c cloud_terrastodon_shell --lib

# Run the top-level binary (default features: mimalloc, blake3, teamy-embed-resource, egui)
<makepad-repo>\target\release\relax.exe run --allow-c cloud_terrastodon -- --version

# Pass a libtest filter after `--`
<makepad-repo>\target\release\relax.exe test --allow-c cloud_terrastodon_shell --lib -- local_window_rpc_authenticates_and_routes_one_request
```

Set `RELAX_CACHE_DIR=<dir>` to a path that does **not** exist yet when comparing two Relax builds or isolating a run. Relax creates the folder with an owner-only Windows DACL so its persistent disk cache stays enabled; pre-creating a folder on a non-system volume (`D:\`, `G:\`) inherits `NT AUTHORITY\Authenticated Users` write access and forces Relax to disable its disk cache (`relax cache: off`).

## Verified workspace coverage (2026-12-23, MSVC)

All commands below ran sequentially against a fresh `RELAX_CACHE_DIR` under default Relax settings (`x86_64-pc-windows-msvc` host target, `RELAX_CTFE=1`, streaming build scripts enabled):

| Command | Cache state | Result | Wall time | Notes |
| --- | --- | --- | --- | --- |
| `relax check cloud_terrastodon` | Cold | 0 errors | 248.93 s | 576 crates, 10,509 files, 4.42M lines, 2.41M types |
| `relax check cloud_terrastodon` | Warm | 0 errors | 189.96 s | Retained 531 dependency crates; `build scripts (70)` 0.65 s; reloads 48 workspace crates |
| `relax run --allow-c cloud_terrastodon -- --version` | Cold native / warm check | Exit 0 | 162.93 s | Compiles `libmimalloc-sys`, `blake3`, `teamy-embed-resource` with MSVC `cl.exe` + `link.exe` (`libnative.dll`); printed `cloud_terrastodon.exe 0.38.0` |
| `relax run --allow-c cloud_terrastodon -- --version` | Warm | Exit 0 | 46.08 s | Restored all 579 crates in 543.5 ms; 34,273 JIT cache hits (0 link failures); `build scripts (70)` 0.59 s |
| `relax test --allow-c cloud_terrastodon_shell --lib -- local_window_rpc_authenticates_and_routes_one_request` | 1st run (dev graph) | 1 passed, 0 failed | 236.52 s | 5.71 s test runtime |
| `relax test --allow-c cloud_terrastodon_shell --lib -- local_window_rpc_authenticates_and_routes_one_request` | Warm | 1 passed, 0 failed | 51.47 s | 0.23 s test runtime |

Earlier multi-crate verification (2026-12-16, 524 tests across `registry`, `azure_types`, `command`, and `shell`) also passed with 0 failures.

## Windows host prerequisites and limits

- **Native C builds (`--allow-c`) on MSVC hosts:** Relax built with `x86_64-pc-windows-msvc` defaults to the `x86_64-pc-windows-msvc` host target, compiles C/C++ build scripts with Visual Studio's `cl.exe`, extracts COFF archive symbols in pure Rust (no `nm.exe` required), and links `libnative.dll` via Visual Studio `link.exe` (falling back to `lld-link.exe` / rustc's bundled `rust-lld.exe -flavor link`). Builds compiled with `x86_64-pc-windows-gnu` keep `x86_64-pc-windows-gnu` as their host default.
- **Cache directory ACLs on non-system drives:** Relax requires its cache directory to be writable only by your user, `SYSTEM`, and `Administrators`. On Windows, folders pre-created under `D:\` or `G:\` inherit `NT AUTHORITY\Authenticated Users` write permissions and cause `relax cache: off`. Either let Relax create `RELAX_CACHE_DIR` itself or remove inherited `Authenticated Users` write ACEs from the cache directory.
- **Cold JIT compilation and tight async deadlines:** During a first cold run of a large parallel test target (`cloud_terrastodon_shell --lib`), lazy JIT compilation contends with wall-clock timeouts. `agent_window::tests::local_window_rpc_authenticates_and_routes_one_request` uses a 10-second `tokio::time::timeout` and can time out on a cold cache; running it alone or warming the cache first passes reliably (`0.23 s` test runtime warm).
- **Development JIT only (no standalone Windows `.exe` / `precompile` yet):** Relax runs checks, apps, and tests in memory and does not yet emit Windows PE executables (`aot_elf` / `aot_macho` only; `PoolV2` precompile is Unix-only). Use Cargo (`.\update.ps1`, which passes `--locked --offline`) for installed release binaries.
- **No workspace workarounds:** Keep compatibility fixes upstream in Makepad rather than altering Cloud Terrastodon code to avoid Relax bugs.

## Upstream Makepad fixes in PR #1623

Each fix is one commit on `TeamDman:fix/relax-rust2024-ctfe-and-windows-fixes` (rebased onto `60cda94fd`) paired with unit or standalone regression tests under `libs/relax/`:

| Commit | Cloud Terrastodon trigger | Fix in Makepad `relax` |
| --- | --- | --- |
| `1f47bedf2` | `linkme = "0.3.36"` distributed slices emit Rust 2024 `#[unsafe(link_section = ...)]` and `#[unsafe(link_name = ...)]` with `concat!`. | Add `Attr::meta_tokens` to unwrap `unsafe(...)` in linkage macro expansion (`parser.rs`), section layout (`sections.rs`), foreign `link_name` lookup (`global_asm.rs`), and sandboxed-module checks (`modules.rs`). |
| `23be6d80d` | Cargo moves long Windows `rustc` command lines into `@<argfile>` response files during `--allow-c` native builds. | Expand UTF-8 line-delimited `@<path>` files when inspecting `rustc` flags in `front/src/native.rs::wrapper`, while forwarding original arguments untouched to `rustc`. |
| `16413dbb7` | Cold-cache streaming build scripts reached files containing hosted item proc macros before the macro world's closure finished. | Defer both early `Work::Parse` jobs and `prescan_hosted` item-macro scans (`ScanOutcome::DeferMacros`) in `preload.rs` and `plan_outline.rs` until `macro_closure_done(Ok(()))`. |
| `e230a658c` | `const fn` expressions matching `&Enum` with match-ergonomics implicit by-ref bindings crashed CTFE (`0xc0000005`). | Bail out of CTFE in `ctfe.rs` (`Pat::Ident` and `offset_of`) when `b.pat_bind_ref` marks a binding as implicitly by-ref. |
| `b96cdf8e7` | Cyclic Facet type descriptors (`Arc<T>::SHAPE` ↔ `Weak<T>::SHAPE`) connected through `fn()` closures failed with false `E0391` cycles. | Remove the eager `const_uses` pre-evaluation loop in `jit/compile.rs` so constants and statics evaluate on demand where lowering reaches them. |
| `4341fd1cb` | Sibling `const _: () = { ... };` blocks expanded from `linkme::distributed_slice` collided with false `E0428` duplicate-definition errors. | Pass `Some(d)` to `collect_body_items` for `const`/`static` items and reparent late-expanded pending macro items inside anonymous block modules to `block_owner[&module]` in `front/src/program.rs`. |
| `23f40e9e9` | Rust 2024 `async \|...\|` closures with destructured tuple, struct, or reference parameters failed borrow checking. | Project pattern-bound parameter locals and subplaces back to signature parameter types in `types/src/borrowck/universal_regions.rs`. |
| `4f766a9db` | Turbofish paths on enum variants, structs, and type aliases with defaulted type parameters left trailing defaults unsubstituted. | Call `fill_type_defaults` in `variant_path_ty` and `struct_path_ty` (`types/src/typeck.rs`) when explicit type arguments are present, leaving unannotated and lifetime-only paths inferred to match `rustc`. |
| `7570dad98` | Root crate build-dependency `embed-resource` (`teamy-embed-resource`) wraps native build steps; naive transitive traversal also flagged C-free `blake3` (`pure`). | Add `embed_resource` to `BUILD_DEPS` and walk transitive non-`run_script` library edges in `front/src/native.rs::native_reason`. |
| `4d50ae7b1` | Default `RELAX_CTFE=1` exhausted 52+ GB RAM across shared constant/static DAGs (`Facet::SHAPE` → registry statics) because `ConstCert` duplicated entries exponentially (`2^N`), and fallback evaluations leaked `Unit::data` bump space. | Store `ConstCert.{keys, items, idents}` in `fxhash::HashSet`s, clear `items`/`idents` when incomplete, and allocate `Unit::data` in `ctfe.rs::const_data` only after `eval_bytes` succeeds (`jit/link.rs`, `cache.rs`, `ctfe.rs`, `pool_cert.rs`). |
| `e101afc0d` | `cloud_terrastodon_pathing` (`directories` → `winapi` → `libwinapi_shell32.a`) and `windows_x86_64_gnu` ship GNU `dlltool` COFF import archives (`lib*.a`), failing at runtime with `foreign function SHGetKnownFolderPath is not available on this host`. | Parse GNU `dlltool` COFF object import members (`.idata$2`..`.idata$7`) in `os/implib.rs` and search `lib{name}.dll.a`, `lib{name}.a`, `{name}.dll.a`, and `{name}.a` alongside `{name}.lib` in `os/proc.rs`. |
| `340fca505` | Temporary git-rev `[patch."https://github.com/TeamDman/figue.git"]` and `[patch."https://github.com/TeamDman/facet-format.git"]` tables redirect sibling `../facet/...` path dependencies inside git checkouts; Relax skipped `[patch."<git-url>"]` whenever a dependency had a `path` field. | Treat path dependencies inside a `Source::Git(parent)` package as belonging to `canonical_url(&parent.url)` during root `[patch]` lookup in `libs/relax/base/src/resolve.rs`, clear the unpatched `path` on `Patch::Git`/`Patch::Registry`, keep `own_path` scoped against the root workspace, and deduplicate mounts via `GitSrc::same`. |
| `491123265` | On Windows, `BuildRoot::take` returns backslash paths; `script_build_dir` (`rsplit_once('/')`) and `place()` (`rsplit('/')`) missed existing cold script build directories on warm runs, thrashing `OUT_DIR` across 539/582 crates. | Split on both `/` and `\` in `script_build_dir` and extract the bare directory leaf via `script_dir_leaf` before calling `root.take` (`front/src/unitgraph.rs`). |
| `7f42bfd7f` | MSVC-only Windows hosts lacked `gcc.exe`/`nm.exe` (`libmimalloc-sys`) and hit `E0463` on MSVC-only host build-dependencies (`vswhom`/`winreg` in `teamy-embed-resource`) because Relax hardcoded `x86_64-pc-windows-gnu`. | Add `CheckTarget::WindowsX64Msvc` (`x86_64-pc-windows-msvc`) as host default on MSVC builds (`options.rs`, `cfg.rs`, `compiler/src/lib.rs`), parse COFF/BigObj archive symbols in pure Rust, handle `{name}.lib` and `+verbatim`/`raw-dylib` modifiers, and link `libnative.dll` via MSVC `link.exe` / `lld-link` with generated `.def` exports (`front/src/native.rs`). |
