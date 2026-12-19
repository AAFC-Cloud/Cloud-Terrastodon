# Makepad Relax compatibility

Cloud Terrastodon passes `relax check` across the full workspace (root crate plus all 47 `crates/*` members) and passes unit tests under `relax test` on Windows x86_64 using default Relax settings (`RELAX_CTFE=1` and streaming build scripts enabled), without source workarounds in Cloud Terrastodon.

Compatibility requires the 12 upstream fixes in [makepad/makepad#1623](https://github.com/makepad/makepad/pull/1623) (branched from `makepad/makepad` `work` at `f372485e1464a4d76cbff24a064ff3362489c9fc`, head `TeamDman:fix/relax-rust2024-ctfe-and-windows-fixes` at `e613a9e6a`). The initial workspace measurements below were captured on 2026-12-16 against Cloud Terrastodon `11072ec1066227f3d607302f57c9d79a4391ae21`, and the `[patch."<git-url>"]` fix (`e613a9e6a`) was verified on 2026-12-19 against `feature/ctmp` (`a8794584`, `relax check cloud_terrastodon_shell`: 32 crates, 119,607 body owners, 0 errors in 43.7 s) with `rustc 1.100.0 (0ef1bc386 2026-11-09)` on Windows x86_64.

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

# Pass a libtest filter after `--`
<makepad-repo>\target\release\relax.exe test --allow-c cloud_terrastodon_shell --lib -- local_window_rpc_authenticates_and_routes_one_request
```

Set `RELAX_CACHE_DIR=<dir>` when comparing two Relax builds or isolating a cold run so neither build reuses compiled artifacts from the other.

## Verified workspace coverage (2026-12-16)

All commands below ran under default Relax settings (no `RELAX_CTFE=0` and no `RELAX_STREAM_BUILD_SCRIPTS=0`).

| Command | Cache state | Result | Notes |
| --- | --- | --- | --- |
| `relax check cloud_terrastodon` | Warm after `azure_types` | 0 errors | 135,659 body owners, 26,434 `eval_items` (21.25 s), 47.2 s check, 196 s wall, 6.40 GB peak PM |
| `relax check cloud_terrastodon_azure_types` | Cold | 0 errors | 40,994 body owners, 7,240 `eval_items` (7.37 s), 13.6 s check, 2.23 GB peak PM |
| `relax test cloud_terrastodon_registry --lib` | Cold | 11 passed, 0 failed | 0.51 s test runtime, 14 s wall |
| `relax test --allow-c cloud_terrastodon_azure_types --lib` | Warm | 304 passed, 0 failed, 4 ignored | 7.81 s test runtime |
| `relax test --allow-c cloud_terrastodon_command --lib` | Warm | 13 passed, 0 failed | 1.56 s test runtime |
| `relax test --allow-c cloud_terrastodon_shell --lib` | Warm | 196 passed, 0 failed | 8.48 s test runtime, 27 s wall |

Total verified across those four crates: 524 passed, 0 failed, 4 ignored.

## Windows host prerequisites and limits

- **C-compiling crates under `--allow-c` need MinGW-w64 `gcc.exe`:** Relax targets `x86_64-pc-windows-gnu` on Windows and compiles native C dependencies with MinGW-w64 (`gcc` and `nm`). Pure-Rust crates and crates whose build scripts skip C compilation under their enabled features (such as `blake3` with `pure`) work on MSVC-only hosts. Running the top-level binary (`relax run --allow-c cloud_terrastodon`) enables the default `entrypoint` feature, which depends on `mimalloc` (`libmimalloc-sys`); on an MSVC-only host without `gcc.exe` on `PATH`, `libmimalloc-sys`'s build script fails with `failed to find tool "gcc.exe"`. `relax check cloud_terrastodon` does not invoke `gcc.exe`.
- **Cold JIT compilation and tight async deadlines:** During a first cold run of a large parallel test target (`cloud_terrastodon_shell --lib`, 196 tests), lazy JIT compilation contends with wall-clock timeouts. `agent_window::tests::local_window_rpc_authenticates_and_routes_one_request` uses a 10-second `tokio::time::timeout` and can time out on a cold cache; running it alone (4.11 s) or re-running the full 196-test suite warm (8.48 s) passes reliably.
- **Development JIT only:** Relax runs checks and tests in memory for fast iteration and never produces standalone executables or libraries. Use Cargo for release builds and distributed binaries.
- **No workspace workarounds:** Keep compatibility fixes upstream in Makepad rather than altering Cloud Terrastodon code to avoid Relax bugs.

## Upstream Makepad fixes in PR #1623

Each fix is one commit on `TeamDman:fix/relax-rust2024-ctfe-and-windows-fixes` paired with unit or standalone regression tests under `libs/relax/`:

| Commit | Cloud Terrastodon trigger | Fix in Makepad `relax` |
| --- | --- | --- |
| `de71fa786` | `linkme = "0.3.36"` distributed slices emit Rust 2024 `#[unsafe(link_section = ...)]` and `#[unsafe(link_name = ...)]` with `concat!`. | Add `Attr::meta_tokens` to unwrap `unsafe(...)` in linkage macro expansion (`parser.rs`), section layout (`sections.rs`), foreign `link_name` lookup (`global_asm.rs`), and sandboxed-module checks (`modules.rs`). |
| `97570e4a4` | Cargo moves long Windows `rustc` command lines into `@<argfile>` response files during `--allow-c` native builds. | Expand UTF-8 line-delimited `@<path>` files when inspecting `rustc` flags in `front/src/native.rs::wrapper`, while forwarding original arguments untouched to `rustc`. |
| `e0a6e4578` | Cold-cache streaming build scripts reached files containing hosted item proc macros before the macro world's closure finished. | Defer both early `Work::Parse` jobs and `prescan_hosted` item-macro scans (`ScanOutcome::DeferMacros`) in `preload.rs` and `plan_outline.rs` until `macro_closure_done(Ok(()))`. |
| `108a9b164` | `const fn` expressions matching `&Enum` with match-ergonomics implicit by-ref bindings crashed CTFE (`0xc0000005`). | Bail out of CTFE in `ctfe.rs` (`Pat::Ident` and `offset_of`) when `b.pat_bind_ref` marks a binding as implicitly by-ref. |
| `afebd7427` | Cyclic Facet type descriptors (`Arc<T>::SHAPE` ↔ `Weak<T>::SHAPE`) connected through `fn()` closures failed with false `E0391` cycles. | Remove the eager `const_uses` pre-evaluation loop in `jit/compile.rs` so constants and statics evaluate on demand where lowering reaches them. |
| `66a40f751` | Sibling `const _: () = { ... };` blocks expanded from `linkme::distributed_slice` collided with false `E0428` duplicate-definition errors. | Pass `Some(d)` to `collect_body_items` for `const`/`static` items and reparent late-expanded pending macro items inside anonymous block modules to `block_owner[&module]` in `front/src/program.rs`. |
| `e9016a139` | Rust 2024 `async \|...\|` closures with destructured tuple, struct, or reference parameters failed borrow checking. | Project pattern-bound parameter locals and subplaces back to signature parameter types in `types/src/borrowck/universal_regions.rs`. |
| `d233b5e02` | Turbofish paths on enum variants, structs, and type aliases with defaulted type parameters left trailing defaults unsubstituted. | Call `fill_type_defaults` in `variant_path_ty` and `struct_path_ty` (`types/src/typeck.rs`) when explicit type arguments are present, leaving unannotated and lifetime-only paths inferred to match `rustc`. |
| `cd5485ff9` | Root crate build-dependency `embed-resource` (`teamy-embed-resource`) wraps native build steps; naive transitive traversal also flagged C-free `blake3` (`pure`). | Add `embed_resource` to `BUILD_DEPS` and walk transitive non-`run_script` library edges in `front/src/native.rs::native_reason`. |
| `0c705c1a8` | Default `RELAX_CTFE=1` exhausted 52+ GB RAM across shared constant/static DAGs (`Facet::SHAPE` → registry statics) because `ConstCert` duplicated entries exponentially (`2^N`), and fallback evaluations leaked `Unit::data` bump space. | Store `ConstCert.{keys, items, idents}` in `fxhash::HashSet`s, clear `items`/`idents` when incomplete, and allocate `Unit::data` in `ctfe.rs::const_data` only after `eval_bytes` succeeds (`jit/link.rs`, `cache.rs`, `ctfe.rs`). |
| `fbf5edacb` | `cloud_terrastodon_pathing` (`directories` → `winapi` → `libwinapi_shell32.a`) and `windows_x86_64_gnu` ship GNU `dlltool` COFF import archives (`lib*.a`), failing at runtime with `foreign function SHGetKnownFolderPath is not available on this host`. | Parse GNU `dlltool` COFF object import members (`.idata$2`..`.idata$7`) in `os/implib.rs` and search `lib{name}.dll.a`, `lib{name}.a`, `{name}.dll.a`, and `{name}.a` alongside `{name}.lib` in `os/proc.rs`. |
| `e613a9e6a` | Temporary git-rev `[patch."https://github.com/TeamDman/figue.git"]` and `[patch."https://github.com/TeamDman/facet-format.git"]` tables redirect sibling `../facet/...` path dependencies inside git checkouts; Relax skipped `[patch."<git-url>"]` whenever a dependency had a `path` field. | Treat path dependencies inside a `Source::Git(parent)` package as belonging to `canonical_url(&parent.url)` during root `[patch]` lookup in `libs/relax/base/src/resolve.rs`, clear the unpatched `path` on `Patch::Git`/`Patch::Registry`, keep `own_path` scoped against the root workspace, and deduplicate mounts via `GitSrc::same`. |
