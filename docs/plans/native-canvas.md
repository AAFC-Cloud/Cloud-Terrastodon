# Excalidraw in Cloud Terrastodon

Work in progress on `feature/ctmp`, starting at `15c4efed`. Review locally before publication. Scope covers local drawings only. No cloud calls, agent execution, grants or changes to the permission system.

## Implementation and verification ledger

1. **Scene and codec foundation** — extend the existing Excalidraw crate. Preserve opaque fields, IDs, order, tombstones and original image bytes. Exercise real upstream files, malformed input, legacy and compressed image metadata. Compare JSON Canvas node and edge semantics against the [1.0 spec](https://jsoncanvas.org/spec/1.0/).
2. **Editing and storage** — share typed actions across egui and `ct excalidraw`. Keep source files untouched. Store managed revisions separately from original assets, support recovery and conflicting writers, and record the last view independently of document edits. Discover scenes only under explicit roots. Validate before listing.
3. **Native portal** — add the main destination, Overview and Folders, document Editor and Export, omnibar addresses and window navigation. Test selection, shape handles, text, paths, keyboard shortcuts, image paste, pan and zoom in headless frames. Keep new drawings useful without setup.
4. **Images and export** — measure distinct 3840 × 2160 fixtures, cold and warm. Cull outside the viewport, bound texture and pending work, build reusable smaller representations, preserve the original for portable export. Record counts, zoom, timings and what each measurement excludes. Show the last viewport in Overview.
5. **Review** — verify actual CLI invocations, registry icons and inert references, inspect screenshots at different sizes, run focused tests and `check-all.ps1`. Record unsupported behavior and remaining risks here as each milestone lands.

## Milestone 1 · editor core

- Added a profile-local library at `config/canvases`. A commit flushes a scene and revision, then atomically updates its head. Simultaneous writers compare the previous head under a file lock. Undo, redo and restore move through persistent references. Moving the viewport or selection leaves the edit date alone. A crash may leave unreferenced assets or an unpublished revision. No automated cleanup removes user data.
- Original encoded image files are verified and deduplicated by BLAKE3 digest. Export writes the Excalidraw envelope with one encoded file at a time. Native files never resolve imported file IDs as paths. Compressed embedded metadata has a 512 MiB decompression safety budget. For larger scenes use plain Excalidraw JSON.
- Six targeted tests passed with `cargo test --offline -p cloud_terrastodon_excalidraw --lib canvas::`. Coverage includes upstream MIT fixtures, Unicode and damaged image metadata, exact unknown fields and source bytes, branch restoration across reopen, conflicting edits, reverse arrows, and last-view framing. This does not measure GPU performance.

## Milestone 2 · discovery, conversion and CLI

- Explicit discovery roots start empty and skip filesystem links and junctions. Validated upstream PNG/SVG scenes and JSON Canvas files can be imported. Export uses fresh destinations and reports format restrictions. Imported JSON Canvas file paths remain inert. The original JSON node and edge data travels with its corresponding drawing element. Independent Excalidraw editors can discard extra metadata.
- All 65 Excalidraw crate tests passed, including the [official JSON Canvas example](https://github.com/obsidianmd/jsoncanvas/blob/d23f60b99a33ae194711658d0750dd1bf066eaaa/sample.canvas), external references, unknown fields, endpoint updates and create-only export. The fixture includes its upstream license.
- Built the normal debug executable offline with the locked dependencies. [The executable test](../../tools/verify-canvas.ps1) passed with a new temporary profile. It created three documents, edited a five-element drawing in one batch, verified a curved arrow, reopened history, undid and redid changes, exported and reimported a drawing, and identified five supported files under the explicit fixture root. [User guide and command examples](../native-canvas.md).
- PNG/SVG output, image performance measurements and desktop interaction remain to be verified.

## Milestone 3 · image pipeline, linked icon sources and static exports

- Linked CT's packaged, zero-sized Azure and Azure DevOps icon types through their existing pure SVG, name and category projections. Nucleo ranks matches. Use Alt+Q for the editor picker. Upstream uses Q alone to lock tools and Shift+G for another action. The selected registry SVG becomes an ordinary portable image.
- Native PNG and JPEG assets retain their original bytes. The clipboard path encodes RGBA once. Reduced RGBA levels at 512, 256, 128, 64 and 32 pixels share one seekable file per digest. A square pyramid costs less than 1.34 MiB on disk. Corrupt or missing preview headers cause a rebuild from the original. These are derived files, separate from revision data. SVG previews disable file and embedded-image resolution. Ink colors are validated before introducing them into SVG attributes.
- PNG rendering streams 64 MiB bands and visits intersecting layers in paint order. It uses source pixels and bundled font outlines. SVG uses escaped text, embedded raster images and sanitized static vectors. Embedding a full editable document is explicitly opt-in. Some animated SVG rules, text shaping, rich fonts, bindings and sketch effects are approximated. The Storage account icon triggers unsupported CSS animation warnings from the SVG parser. Its static graphic is visible.
- All 70 crate tests passed, as did targeted Clippy. The executable test now exercises fuzzy lookup, image and icon insertion, a seven-element Excalidraw round trip, and embedded SVG/PNG reimport. It ended with five managed documents. Inspected the 1350 × 900 PNG output at 1.25×. Pixel tests also cover a cropped, mirrored image and test that a viewport export retains offscreen content only in editable metadata.
- Editor performance still needs real measurements. Unit tests on the preview files alone do not establish frame time, texture residency or paste latency.

## Design notes and sources

- Existing `ExcalidrawScene` emits a deliberately narrow discovery diagram. Its sibling `ExcalidrawInteractiveDocument` preserves extension fields as JSON at the transport boundary. Reuse that boundary and keep typed editable geometry separate from binary storage. Avoid reparsing the scene during paint.
- [Excalidraw](https://github.com/excalidraw/excalidraw/tree/82d5847e5) was inspected locally at `82d5847e5` (MIT). See `packages/excalidraw/data/{json,image,encode}.ts`, `scene/export.ts` and `appState.ts`. The [document schema](https://docs.excalidraw.com/docs/codebase/json-schema) carries element change metadata and embedded files. It has no portable undo log. Use CT-owned history. Keep view state out of the source. PNG uses a MIME-keyed tEXt chunk and SVG uses versioned comment-delimited base64, including a legacy encoding. A file extension alone proves nothing.
- Shortcut sources are `components/Tools.tsx`, `components/App.tsx` and `actions/action{Finalize,History,Canvas}.tsx`. Selection V/1, rectangle R/2, diamond D/3, ellipse O/4, arrow A/5, line L/6, text T/8, hand H. Multiple clicks commit path points. Clicking the last point again or pressing Enter or Escape finishes a path. Command/Ctrl+Z undoes, Shift+Command/Ctrl+Z or Command/Ctrl+Y redoes. Shift+1 fits the drawing, Shift+2 and Shift+3 target selection.
- Other checkouts were identified as `excalidraw/cli` at `d1e716f` and the `AAFC-Cloud/excalidraw-vscode` fork at `06bb63c` with `excalidraw/excalidraw-vscode` upstream. Neither is a runtime dependency.
- Follow `AGENTS.md` and TeamyStyle. Keep input types, operations and results discoverable. Window navigation accepts managed identifiers. Imported addresses and file references are data and must never resolve or run on their own.
