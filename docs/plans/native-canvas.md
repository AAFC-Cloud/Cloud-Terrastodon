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

## Milestone 4 · native editor and measurements

- Built portal navigation for Excalidraw, Overview, Folders and the document Editor, Export and History views. The window CLI accepts only managed IDs for drawing routes. Rendering and editing stay in egui. A dropped resource tab becomes an inert text reference. The source tab and application permissions are unchanged.
- An editor projects typed scene geometry once per change. Most gestures apply immediately. Ordered writes run under CT's shutdown tracker. History and image changes also use that ordered worker. Independent background jobs handle thumbnail and texture data. The editor checks for saved changes on a three-second interval while visible.
- Verified nine desktop checks with the real editor running in headless egui passes. Coverage includes keyboard and pointer input, multi-click paths, selection and resize handles, undo and redo, tab references, navigation parents, paste focus and image reuse. One benchmark is opt-in. The core suite passed 71 regular tests plus a separate scaling comparison.
- Ran the real debug executable in a fresh profile, using an offscreen window with no account. The first capture found duplicate widget IDs in Overview and a missing plus glyph. The cause was registering a second interaction over table cells that already supported dragging. The fix uses a single hit target per visible drawing, with a two-size regression for regular and middle clicks. The script [review-canvas.ps1](../../tools/review-canvas.ps1) automates this visual check. The new 1280 × 800 Overview capture showed the incident routing close-up and narrower saved pipeline viewport without widget warnings. The 900 × 610 editor at 55% and 1280 × 800 editor at 100% showed all five static registry icons, four arrows and seven labels.
- User guide and CLI examples are in [native-canvas.md](../native-canvas.md). Static pictures will differ from Excalidraw's sketch renderer. Imported complex bindings, text wrapping, fonts and custom visual effects can display differently. The clipboard routing regression uses synthetic events. No personal clipboard or cloud data was accessed.

### Initial image performance results

Reproduce in the existing debug profile. Run the two test commands separately. Both generate their inputs locally.

```powershell
cargo test --offline --locked -p cloud_terrastodon_ui_egui --lib -- canvas_benchmark::distinct_4k_screenshots --ignored --nocapture --test-threads=1
cargo test --offline --locked -p cloud_terrastodon_excalidraw --lib -- canvas_raster::tests::preview_costs --ignored --nocapture
```

Synthetic distinct 3840 × 2160 desktop images, a 1536 × 864 viewport at one physical pixel per point and an empty texture cache before each view. The test generates the same PNGs, mip files and native scene used by ordinary paste, reopens the saved document, polls the real texture workers, then pans for 180 warm frames. A cold cache here can still benefit from the OS file cache. CPU frame time includes egui drawing and tessellation of the surface. It excludes OS clipboard acquisition, portal chrome, GPU transfer, presentation and display synchronization. Resident MiB counts egui-reported texture bytes. Peak process memory includes worker buffers, scene metadata and the renderer.

| Distinct 4K sources | Zoom | Visible | Original decodes | Resident MiB | All previews ms | Full requested detail ms | Warm p50 / p95 ms |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 100% | 1 | 1 | 31.64 | 27.8 | 712 | 0.096 / 0.133 |
| 1 | 25% | 1 | 1 | 2.25 | 11.9 | 556 | 0.101 / 0.117 |
| 1 | 35.14% fit | 1 | 1 | 9.00 | 26.7 | 700 | 0.101 / 0.118 |
| 16 | 100% | 1 | 1 | 31.64 | 25.2 | 523 | 0.077 / 0.101 |
| 16 | 25% | 4 | 4 | 9.00 | 29.5 | 916 | 0.253 / 0.328 |
| 16 | 8.51% fit | 16 | 0 | 9.00 | 108.9 | 109 | 0.164 / 0.411 |
| 64 | 100% | 1 | 1 | 31.64 | 19.6 | 473 | 0.074 / 0.082 |
| 64 | 25% | 4 | 4 | 9.00 | 33.0 | 825 | 0.090 / 0.113 |
| 64 | 4.23% fit | 64 | 0 | 9.00 | 339.2 | 339 | 0.344 / 0.379 |

No additional image reads or texture submissions occurred during any of the warm pans. The 64 originals total 2,025 MiB uncompressed and 56.75 MiB as synthetic PNGs. Reopening the native scene took 15.9 ms. The quarter view submitted 11.25 MiB including temporary preview levels. The fitted view submitted 9 MiB in total, at most 0.422 MiB per frame. A single 4K detail upload can still be 31.64 MiB. The cache has a 128 MiB residency budget per window, three in-flight jobs and an 8 MiB soft upload threshold per pass.

The first 64-image run took 1,084 ms median per 4K paste including PNG encoding, persisted source and preview generation. The coverage-weighted reducer reduced a separate 512-pixel preview comparison from 574 to 95 ms. The next full run measured 890 ms median and 1,136 ms p95 per paste. This is background work. The 100% view previously waited 473 ms for an original. Prioritizing an existing small image cut time to first display to 20 ms on that view. These are measurements of debug binaries on the owner's machine, with other builds possible. Timings will vary.

### Progressive paste and zoom transitions

The encoder now produces its 512-pixel preview before encoding the lossless PNG. The editor paints that preview while the ordered undo queue waits. Each paste remembers its original coordinates, viewport and scale. Three encoders can prepare work concurrently. A later paste may appear first on screen, but save and undo order still follow the gestures. A Windows clipboard sequence change before capture finishes reports a retry instead of pasting a different screenshot. Text from egui also suppresses an accompanying paste shortcut. Incoming pixels stay off the UI thread.

```powershell
cargo test --offline --locked -p cloud_terrastodon_ui_egui --lib -- canvas_interaction_tests::burst_pastes --ignored --nocapture --test-threads=1
```

- Twelve synthetic 4K gestures entered the real editor queue in 0.51 ms. First paint took 126 ms, including fixture generation. All twelve persisted in 4.01 s. During 254 headless frames with panning, CPU p50 / p95 / max were 1.07 / 1.65 / 25.89 ms. Preview textures used 6.75 MiB and the largest single frame submitted 1.12 MiB. This is a generated RGBA input test. It never reads the system clipboard.
- A repeat of the 64-image run measured 92 / 119 ms p50 / p95 to prepare a preview, and 649 / 781 ms to finish each image including storage. Reopening took 17.65 ms. All 64 images fit in 9 MiB in 339 ms at 4.23%, with 0.338 / 0.368 ms warm frame p50 / p95. The 100% and 25% views showed their previews in 21 and 32 ms, respectively. Results depend on machine load.
- A regression holds the first encoder, allows the second preview to appear, zooms the viewport, then checks persistence, colors, placement and undo. A separate zoom test alternates a 1280 × 720 image between 10% and 100% six times and requires one original decode.

### Revision inspection and export framing

- History loads the selected prior scene in the background and keeps one active scene read per editor. The current editor stays open and unchanged. History and Export share this selection. The same `open_at` method serves `ct excalidraw show` and `export` with `--revision`. Reading an old branch clears any current selection and uses the last viewport. A historical snapshot cannot overwrite a newer head.
- Export displays the world area and pixel dimensions of a PNG or SVG before writing. The static renderers and preview share the output calculation. The preview uses native egui approximations of fonts, paths and images. JSON Canvas preview shows the source before conversion.
- The real CLI fixture now inspects and exports r1 after undo, reimports five elements, confirms the head stayed empty and then redoes the original edit. Six temporary drawings were created. The two-width egui test picks an older row, views its Export form, checks the stored head, then clicks Restore and verifies the revision of that semantic action.
- The CLI now uses the same per-account library as the desktop when its executor has a demo scope. This includes assets and folder preferences. Existing authorization and account selection are unchanged.

### Closing and recovering a drawing

- Ordinary desktop shutdown flushes debounced selection and viewport changes. It waits for a queued image or save to finish before allowing the existing work-item guard to proceed. A failed concurrent save and unfinished text, references or multi-point paths stay available for review. A forced cancellation or process termination cannot provide that guarantee.
- The regression delays a paste, zooms, requests close, verifies the new viewport on reopen, then creates a conflict with a second writer. A rejected copy with an empty title leaves the draft available. A successful recovery keeps both the newly saved external version and a fresh two-element drawing with its own undo history.
- Export → Copy in CT and `ct excalidraw copy ID TITLE [--revision N]` use the same local copy operation. The new drawing shares immutable image bytes and retains the selected viewport. A recovery discards its in-memory conflict only after the new drawing has committed.
- The built executable’s CLI check created seven isolated drawings, including a copy of a prior revision. A background 1024 × 720 window closed normally. Opening the saved document through the CLI confirmed the latest 628 × 531 editor viewport, 55% zoom and unchanged revision 6. Workspace switching now checks both directions for pending saves and unfinished drawings.

### Connected drawings

- Read `packages/element/src/{types,binding}.ts` and upstream binding and duplication tests at `82d5847e5`. New arrows use `elementId`, `fixedPoint`, `mode: "orbit"` and reciprocal `boundElements`. Snapping uses the upstream 5-unit gap plus half the stroke width and a zoom-dependent 15 to 30 world-unit threshold. CT uses a simpler shape intersection and keeps bends in world space. It does not implement the upstream elbow router, automatic orbital side changes or new connections to tilted elements.
- Point edits, dragging, resizing, copying and deletion keep supported connections in sync. Ctrl when finishing a path keeps the endpoints free. The semantic CLI opts in with `"bind": true`. Existing JSON Canvas edges retain node routing. Live and committed paths share arrowhead geometry. Selection uses the same screen-spaced handles for drawing and picking at any vertex count.
- All 77 regular core checks and 15 focused desktop checks passed. The headless test compares drag previews and committed geometry, detaches and reattaches, reopens the drawing and undoes the attachment. It picks actual painted handles in a 201-point line at 100% and 250%. The CLI fixture moved the endpoint of a curved connector on an independent copy, verified its bend stayed fixed and inspected both ends of the relationship in a portable export. Seven isolated drawings passed.

### Image navigation and high-DPI measurements

- Reproduce with `./tools/review-canvas.ps1 -ImageBenchmark -Sizes 1640x900` after building the debug executable. A fresh, create-only temporary profile keeps the measured drawings. CT's background window then opens each drawing and fits it to the real editor area via `ct excalidraw edit`. Verified all four window captures including the 8 × 8 grid at 3.5%.
- The headless render surface is 1536 × 864 logical points. The 64 distinct synthetic desktops at 3840 × 2160 cost 2025 MiB as RGBA. Their lossless originals occupied 56.75 MiB on disk and derived levels another 66.51 MiB. The saved scene opened in 16.64 ms. Times below include egui tessellation and measuring texture submissions, excluding GPU presentation and OS clipboard access. Cold means an empty texture cache and prebuilt on-disk levels, with OS file caching uncontrolled.

| Screenshots | Zoom | Display scale | Visible | Ready ms | Original decodes | Resident MiB | Warm p95 ms |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 100% | 1× | 1 | 587 | 1 | 31.64 | 0.127 |
| 16 | 8.51% | 1× | 16 | 61 | 0 | 9 | 0.177 |
| 16 | 8.51% | 2× | 16 | 321 | 0 | 36 | 0.196 |
| 64 | 100% | 1× | 1 | 478 | 1 | 31.64 | 0.086 |
| 64 | 25% | 1× | 4 | 107 | 0 | 9 | 0.104 |
| 64 | 4.23% | 1× | 64 | 43 | 0 | 9 | 0.371 |
| 64 | 4.23% | 2× | 64 | 148 | 0 | 36 | 0.375 |

- A compressed 1024-pixel detail level cut the 16-image high-DPI load from 2.71 seconds to 321 ms. Older pyramids still work and gain detail on demand. Full-resolution rendering and export retain the original. One full 4K texture can still submit 31.64 MiB in a frame. The 128 MiB bound covers resident textures. Worker buffers, paste pixels, uploads awaiting presentation and scene metadata cost extra.
- Three concurrent readers can prepare small levels ahead of the next frame. The editor defers upgrades during movement until the camera has been still for 100 ms. Four pinch sweeps across the 64-image drawing previously triggered 26 more reads, ten source decodes, 81.14 MiB of uploads and 623 ms to settle. Repeating the same 116 movement frames used zero extra reads, decodes or uploads, with no missing previews, immediate settling and 0.518 ms CPU p95.
- The preview shown while the original is encoding samples nine alpha-weighted points per output pixel. The final mip uses coverage from the full image. On 64 individual pastes the provisional preview took 8.27 ms median and saving took 737 ms median. For 12 concurrent 4K paste gestures the first preview appeared after 49 ms and all twelve revisions were durable in 4.84 seconds. Enqueue time was 0.54 ms and CPU p95 was 1.68 ms over 303 panning frames, with a 22.31 ms maximum. Regular checks passed for 79 core tests and 16 focused desktop tests.

### CLI address fidelity

- The CT host generates the address from the registered Excalidraw arguments via Figue and the portal's existing shell quoting. No operation types moved. Export and its preview use the same options as the CLI address. Only a valid destination with a clean saved drawing offers an export. Tab routes remain independent of local output paths.
- Verified against CT's registered host parser with a historical selection, scale, framing, embedded scene and a path containing spaces, dollar signs, straight and curly quotes. In wide and compact headless layouts, clicking revision 1 and entering a destination kept the original revision 2 drawing unchanged. All 18 selected desktop checks and the new entrypoint integration test passed. Swapping format drops inapplicable options.

### Native file drops

- File drops are claimed only inside the receiving drawing or library pane. Overview uses the same validated import as the CLI and leaves sources intact. Folders only fills a field. An editor drop preserves original PNG or JPEG bytes, including embedded metadata. A multi-file drop uses the current viewport for a grid of independently undoable insertions. File insertion and clipboard paste share the same three preparation workers and ordered commits.
- In headless egui, a drop above the drawing stayed available to the shell. A mixed unsupported batch produced feedback and left the drawing untouched. A JPEG and a real upstream embedded PNG arrived in input order with nonoverlapping bounds and identical bytes, even with an immediate zoom. Undo kept the first image. The same PNG on Overview opened its editable scene while a plain PNG produced an error. A folder drop wrote no settings and started no scan. These tests exercise native egui events without touching the user's clipboard or desktop.
- All 79 regular core checks and 19 focused desktop checks passed. The separate 12-image burst produced its first preview in 47.9 ms and saved in 4.77 seconds, with 1.61 ms CPU p95 over 300 frames.

### Text on shapes and arrows

- The local upstream sources `components/App.tsx`, `components/App.text.ts`, `actions/actionBoundText.tsx`, `textElement.ts` and `linearElementEditor.ts` informed the gestures, container padding and arrow positioning. New labels use regular text elements with `containerId`, reciprocal `boundElements`, `originalText` and a midpoint `labelPosition` for arrows. The editor honors imported alignments and retains the original inset on translation. Older arrow labels without a position use the center of the path by vertex order.
- Selecting a label selects its owner. Move, duplicate and delete include the label in a single gesture. Width changes reflow from the original wording using the same bundled font advances as the PNG renderer and Unicode word and grapheme boundaries. CT approximates upstream fonts, glyph shaping, kerning, and curve length. The words transfer to JSON Canvas group or edge labels only with explicit permission for layout loss.
- Four core regressions cover multi-line and Unicode text, arc distance and moving endpoints, reciprocal references, IDs, independent copies, undo after reopening, the existing interactive CT demo and exports. A synthetic Text tool test initially failed to save a new arrow label after the pointer release followed dialog creation. The field now opens on release.

### Passive viewport updates

- The first layout capture after the label work found a stale save. A drawing cached in Overview first saw a new zoom through the CLI. Opening that drawing changed its pane dimensions and tried to save them with an older viewport. CT displayed a conflict even though the user had made no edit.
- Pane size now yields to an active writer or a newer saved view. A skipped save keeps the writer's original comparison state until the cached drawing is actually refreshed. A subsequent content edit from a stale editor still needs conflict resolution. A different pane size alone does not cause two open windows to invalidate each other.
- 84 regular core tests and 21 focused desktop checks passed. These cover changing the viewport with another editor, opening the cached drawing, refreshing to the newer view, contending with an active writer, and keeping the conflict guard for user edits. A separate CLI fixture exercised creation, movement, removal of the text binding, undo, the reciprocal records in Excalidraw and group and edge labels in JSON Canvas.

- Repeated the actual CLI and desktop capture sequence in two fresh hidden windows after rebuilding. The 1420 × 860 window showed the routing diagram at 100%, and 980 × 650 showed it at 53%. Both displayed four attached shape labels, two centered curve labels and no false conflict. The script produced twelve layouts and both windows closed cleanly.

### Excalidraw selections

- The pinned upstream `clipboard.ts` recognizes scene, clipboard and API clipboard envelopes. CT accepts their complete element records, including the upstream ellipse test, but does not synthesize missing element geometry from API skeletons. Copy strips the source header, app state, unselected elements, deleted records and unrelated images. Original bytes travel with selected images, including areas outside a crop. Ordinary text and unrelated JSON paste as text.
- The desktop and registered `copy-elements` and `paste-elements` operations use the same transfer. A cut publishes to the destination before committing deletion. An existing file, failed delivery or stale editor cannot remove elements. Duplicate uses the same link and group remapping directly without reading or encoding any image. JSON Canvas edges require both nodes.
- Two additional regressions first demonstrated that fitting the pasted selection could crop a wider arrow label and that a malformed CLI file lost its parse error. Fit now measures the visible bounds of owners and their attached labels. Only the desktop's text fallback treats malformed JSON as text.
- 91 regular core tests passed, plus 22 selected desktop tests, the registered CLI address test and scoped Clippy. The rebuilt offline CLI copied seven elements and two assets to a second drawing in a fresh profile, verified the remapped endpoints and undid the cut. The headless editor used a test delivery channel and simulated a rejected cut. These checks left the user's clipboard alone. The desktop checks and CLI smoke test preceded the last two core fixes, which were verified in the core suite.

### Library reliability and Windows discovery

- The first read-only Neon High review of the canvas code identified several failure cases. Reproductions cover a corrupt head, stale and duplicate IDs, a brief lock overlap, malformed scene objects, unrelated JSON and Windows path handling. The first Neon packet was truncated before most of the texture UI. Those files need a separate review.
- Overview and the registered list operation now return healthy summaries plus separate read errors. Opening a drawing normalizes selection without weakening the comparison with the exact stored head. Intentional edits wait on the worker for any overlapping writer and compare the head after locking. A pane-size update still yields to other work.
- A discovery root records its resolved path, including any ancestor junctions. A redirected root needs a new selection. Directory walks skip nested links, junctions and files marked for recall. Windows recall flags were tested synthetically, without a live synced folder. The existing locked dunce library keeps ordinary Windows paths readable. A damaged drawing object is reported, and unrelated JSON is skipped.
- Passed the 96 regular core tests and 22 selected desktop checks, scoped Clippy and an offline executable build. The real CLI fixture verified an explicitly chosen Windows junction, skipped a nested junction to a sibling folder, handled case variants and pinned a subfolder under an alias. It kept seven healthy drawings available alongside one deliberately broken head. An offscreen 1250 × 805 capture with no account showed the collapsible warning above seven recent drawings and their viewport previews. The window closed cleanly.

### History, paste and window close

- The pinned upstream `actions/actionHistory.tsx` leaves unfinished paths and gestures alone. The toolbar and keyboard now share a guard. Empty history includes a first resize still being saved. Rapid commands resolve against the head in order, so the UI can safely exhaust the stack while the CLI continues to report unavailable steps. Camera updates, Fit and queued text remain usable while an image is being prepared.
- The existing app-wide poll already saves inactive views. A new test proves it without calling the editor or closing the window. A late paste or library job failure now interrupts closing until the editor or library has displayed the error. Closing ignores whitespace in a new text field while preserving actual changes to existing text.
- A fixed lower zoom clamp could reverse zoom-out after Fit on a very large drawing. The camera now accepts any positive scale whose viewport stays finite. A billion-unit scene test checks both monotonic zoom and the world point beneath the cursor.
- Passed scoped Clippy, 97 regular core tests and 27 selected desktop checks. The new egui checks cover a pending resize, unfinished path, inactive save, failed paste, failed export, Fit during a held image capture, mixed text paste, and five rapid undo then redo requests on three steps. All six relocated tests were compared against the originals. The separate 12 × 4K burst produced its first preview at 64.4 ms and saved all images in 5.24 s. Over 327 frames, CPU p50 was 1.34 ms and p95 was 2.04 ms with a 38.0 ms maximum. This headless measurement includes tessellation and excludes the OS clipboard and GPU.

### Source image fidelity and cache recovery

- A typed BLAKE3 key validates the existing hex format before it reaches a file path. The typed PNG, JPEG and SVG media values follow the Excalidraw files map. Wrapped or unpadded base64 decodes once at import. Malformed base64 reports the file ID before a drawing is published. Opaque data URLs stay outside revision JSON and round-trip without fetching their targets.
- Missing, damaged or unwritable previews can fall back to verified originals. Initial writes are create-only, including simultaneous pastes. A known damaged level can be replaced atomically. Original files are never repaired from derived pixels. Pasting an SVG now measures its parsed dimensions without a temporary raster.
- The wrapped PNG assertion failed on the previous executable and passed on the new build in the isolated seven-document CLI check. The new executable reopened revision 5 from a previous build with all seven elements and exported the source PNG and registry SVG with identical data URLs. Passed 103 regular core tests, 27 selected desktop checks, scoped Clippy and an offline executable build. Tests include concurrent cache publication and repair, a blocked cache path and a 250 KB opaque URL. The upstream animated icon still emits CSS warnings for unsupported animation selectors during static rendering.

### Upload budget across panes and repeated layout

- The previous detailed view could submit 31.64 MiB in one frame. Workers now split large image levels into row bands with a one-pixel sampling border. All panes share an 8 MiB per-frame upload allowance even on a repeated egui pass. A new level replaces the existing preview only when all its bands are resident. The 128 MiB texture budget includes staged bands. Up to 8 MiB separately covers provisional feedback across pending pastes. Original pixels and the durable save order are independent of these limits.
- Tests reconstruct source coordinates through clipped and mirrored bands, compare the upload bytes with egui's actual texture deltas, interrupt detail by panning away or zooming out, and request 3% and 100% from two panes in a double layout. Worker-side counters include completed decodes whose result is no longer wanted. No timing assertion depends on machine speed.
- Two initial 64-image runs at 4.234% and 1× took 289 ms and 56 ms for all previews. The first single-image preview on that first run was an outlier at 1.31 seconds, then 28 ms on repeat. The warm p95 in the 64-image runs was 0.88–0.89 ms. Removed repeated map construction and request planning on settled frames. CT's no-account 1640 × 900 review script captured all three scene sizes and Overview. The additional 100% crop crosses source row 544. The chart, sidebar and pale background remained continuous there.
- After tuning, scoped Clippy and 32 selected tests passed. The distinct 3840 × 2160 benchmark passed at 1, 16 and 64 images, with no upload over 7.998 MiB. The 64-image drawing reopened in 17.82 ms. At 4.234%, 1× and 2× fit used 9 and 36 MiB of textures, completed in 62 and 184 ms and had warm CPU p95 of 0.535 and 0.611 ms. No original decoded at fit or 25%. At 100% one image was visible, the preview took 11.52 ms and full detail took 845 ms with one original decode. Across 116 rapid zoom frames there were no missing previews, additional reads or uploads. The 12-image burst had 57 ms to first preview, 5.16 s to durable storage and CPU p95 of 2.63 ms with a 34.46 ms maximum. Timings include egui tessellation and exclude GPU presentation and OS clipboard capture.

### Recovery for commands resolved on the writer

- The second read-only Neon review identified a real mismatch. A command prepared on the worker used its own error path, so an external write during a paste could bypass recovery. The store now attaches typed context to failed publication. A queued transfer failure reports each unreadable file and continues. A failed publication stops subsequent commands, reports the count and offers a copy including the prepared edit. History failures preserve the last displayed state.
- The toolbar no longer takes a writer lock or compares scenes to determine whether the first content edit can be undone. A non-cut copy keeps the current document and focus, completing a paste respects a newer dialog, and copying or cutting during an incompatible edit explains why it cannot start.
- Passed scoped Clippy, 103 regular core tests and 35 selected desktop checks. Five stale-command cases cover undo, cut, text paste, pixel paste and icon insertion. The tests reopened recovered copies, checked the concurrent change on disk and proved the next clipboard callback never ran. A batch with two missing files retained both errors and saved its valid image. The clipboard callbacks use synthetic local data.
- Checks outside the review packet confirmed that the existing tracked blocking helper already defers disk writes, hit testing and editing already guard locked elements, and cut delivers the selection before publishing a removal. The tab content builder already scopes widget IDs per tab. Shared gesture and camera ownership across panes still needs separate coverage.

### Clipboard routing and concurrent screenshot capture

- A text paste triggered from a menu or Shift+Insert used to swallow the next image-only Ctrl+V. The focused editor now inspects the available formats for an unmatched V release. On Windows this metadata check avoids reading the same large text selection twice. The explicit Paste image action accepts a clipboard that also contains text. A Windows sequence number is checked before and after a capture when available. Missing change tracking no longer blocks every paste.
- Three PNG encoders share one extra clipboard capture slot, so the next screenshot can be captured even with all encoders busy. File paths wait without holding decoded pixels. Waiting is cancellable, and a dispatched blocking job remains tracked. A concurrent test exposed a stall when a slow capture held the extra slot after an encoder became free. The queue now takes either available slot and publishes in original paste order.
- Scoped Clippy passed. The 41 regular selected desktop tests passed four times, including three runs with 12 test threads. New tests cover mixed shortcuts, unknown counters, capture ahead of encoding, a released encoder, cancellation and an abandoned request. The separate 12 × 4K burst enqueued in 0.54 ms, showed its first preview at 48.64 ms and saved in 5.15 s. Across 323 headless frames CPU p50 was 1.165 ms, p95 was 1.829 ms and the maximum was 30.625 ms. Synthetic capture callbacks preserve the owner's OS clipboard. The timings omit OS clipboard access and GPU presentation.

### Native resolution and damaged previews

- The third independent Neon review found an ambiguous 512-pixel cache header. Source dimensions now distinguish an exact 512-pixel raster, a 513–1024 image whose detail is the original, and a larger source with a separate 1024 PNG. A native resident satisfies later zoom requests. The image cache checks the header and only the requested raw level, using the PNG's own checks for compressed detail.
- New readers use `mip-v2` without changing older cache files, original images or revision data. A first request at high zoom now repairs a damaged preview from a verified original. Disposable levels use atomic rename without a durability flush. Revisions, user exports and original assets still request durable writes.
- Passed 105 regular core tests, 42 selected desktop tests and scoped Clippy. Tests cover exact boundary dimensions, extreme aspect ratios, truncated and same-length damage, a legacy cache, an unavailable preview directory and concurrent repair. Repeated zoom changes up to 10× on 512 × 512, 800 × 600 and 1920 × 1080 originals left texture handles, requests, uploads and source decode counts unchanged. The synthetic 12 × 4K burst took 65.35 ms to its first preview and 4.91 s to durable storage. Headless CPU p95 was 1.97 ms over 307 frames and the maximum was 33.29 ms. A single run cannot isolate the effect of reducing cache flushes.

### Shared image scheduling under pressure

- Each surface registers demand with a stable egui ID. The portal's existing frame-end hook schedules once after all panes and immediate secondary windows. One root frame allowance covers repeated passes. A small stationary preview cannot promote another camera's moving detail. A zoom-out cancels an incomplete level in the same pass. Closing a view withdraws its unfinished requests. Workers wake the root when results arrive, without polling timers for another pane.
- Once a preview arrives, the planner knows the source aspect ratio. A two-screen regression initially decoded three originals because refinement used a stale square estimate. With a fresh estimate there are two decodes and both 3840 × 2160 images reach native size. The planner reduces the largest allocation first if all levels cannot fit together. It reserves room for a complete replacement before staging its bands. Under tight overlap, a 2048-pixel preview may briefly use its cached 1024 level during a 4096 upgrade. Visible neighbors keep their original handles.
- Scoped Clippy and 44 selected desktop tests passed. The additional pressure test compares the cache with egui's own texture allocations on every frame. Both the one-pane and split four-image tests reached 112.344 MiB and peaked at 116.078 MiB. The split six-image case reached 119.344 MiB and peaked at 123.078 MiB. Each upgrade decoded one original, evicted zero neighbors and submitted at most 8 MiB per frame. Repeat with `cargo test --quiet --offline --locked -p cloud_terrastodon_ui_egui --lib -- canvas_benchmark::pressure::large_upgrades --ignored --nocapture --test-threads=1`.
- The 64-image fixture uses 2,025 MiB of raw input, 56.75 MiB of original PNGs and 66.52 MiB of disposable previews. The CPU benchmark now measures the first frame that paints the submitted pixels. During the hidden-window review run, at 4.234% all 64 were visible at 96 ms at 1× and 226 ms at 2×. Warm CPU p95 was 0.716 and 0.808 ms. An earlier run took 61 and 161 ms. Neither size decoded an original. The 116-frame zoom sweep had no missing previews, reads or uploads. At a 100% four-screen junction, previews arrived in 31 ms and detail took 1.36 s, with four original decodes, 104.201 MiB of textures and 7.998 MiB peak submission. These debug timings exclude the OS clipboard and GPU presentation.
- The rebuilt CLI passed `./tools/verify-canvas.ps1` in an isolated profile. The image review script saved six offscreen layouts at 1640 × 900. At 3.5% the editor fit all 64 screenshots. At 100% the chart stayed continuous across the upload boundary. The four-screen junction showed the expected spacing and a softer lower-right preview under pressure. Exports still read the originals.

### Protect split panes and pending recovery input

- The portal changes the current tab while drawing each pane. Only the selected pane now owns gestures and records the size of a shared viewport. The other pane paints at its local size. Dropped tabs use the recipient's dimensions. Unrelated button releases cannot complete a drag. A press on the same frame as zoom uses the new coordinates. Losing focus cancels an unfinished drag.
- A tab visit is identified by the existing tab ID and generation. An import, new drawing or recovery that completes after navigation opens in the background. A conflict hides the modal so the recovery buttons remain reachable. A published copy resumes pending text, label or path input with the original selection. Applying it creates an independent edit on that copy.
- Scoped Clippy and 49 selected desktop tests passed. Tests alternate drawing order in two unequal panes and verify one saved shape, no idle viewport writes and a stable preview. The three recovery cases check a selection flush during close, then a prompt for the draft. Each applies and undoes exactly once without changing the other writer's revision. The first run of the new test incorrectly assumed close would skip that selection write.

### Read metadata only for visible resources

- Overview enumerates managed drawing summaries. Folders reads the list of configured roots. Scanning inside those roots still requires an explicit request. The editor, history and export views each check only the open drawing's summary while clean. Per-resource asynchronous slots share a three-second refresh interval and discard outstanding reads on writes.
- Scoped Clippy and 50 selected desktop tests passed. A healthy drawing opened alongside a damaged sibling and a broken folder configuration. Overview reported the one unreadable drawing and Folders reported its own error. A pending dialog survived a simultaneous external update. After the initial read, 120 consecutive editor refresh calls issued no further requests. Changes in viewport size alone still leave the live editor open.

### Keep image failures visible

- The Editor footer lists visible image problems with the element ID and the worker's reason, even when a cached preview could be painted. Retry clears only the failed sources in that view. An unsupported embedded representation has no worker to retry and does not cause a network or filesystem lookup.
- Scoped Clippy and 51 selected desktop tests passed. A synthetic 1280 × 720 original was damaged after preview creation. The surface continued showing the same preview and made no further requests for 40 frames. The test opened the footer menu, verified the integrity diagnostic, repaired the test image, clicked **Retry visible images** and observed one request, a new texture and no remaining warning.

### Preserve original image formats and check each source

- Compared the pinned upstream list in `packages/common/src/constants.ts` with the CT decoder. Enabled BMP, GIF, ICO and WebP on the existing `image` dependency. The offline lockfile adds the cached image-rs GIF and WebP codecs (MIT or Apache-2.0) and color_quant (MIT). The native editor accepts JFIF, animated PNG and mixed raster drops. Use the receiving pane's dimensions to lay out a grid without resizing the active pane's saved viewport.
- Interactive previews and flattened export show a still. GIF and animated PNG fixtures contain different first and second frames. Tests compare the displayed pixels and recover byte-identical originals in separate libraries from editable JSON, PNG and SVG. JSON Canvas asset files also match the source. AVIF decoding and general SVG file placement remain unsupported. External addresses and file references stay inert.
- `ct excalidraw images ID` gives a read-only diagnostic for the whole scene, current viewport or a revision. The check visits each distinct source in use once, groups copies, records unavailable assets alongside healthy ones and bypasses the preview cache. A fixture checks damage to an offscreen source, then damage to a visible one.
- Scoped Clippy, 108 document tests, 52 desktop tests and 3 CLI tests passed. The actual debug executable passed `tools/verify-canvas.ps1` in a fresh profile. Its checks included two offscreen uses of one GIF, image grouping, original dimensions, viewport and revision filtering, and exact source bytes in the editable export. The SVG reader still reports unsupported CSS selectors and animations for some icon artwork.

### Check input ownership during split and window changes

- Neon's fourth read-only review flagged pane selection, clipboard commands and gesture lifetimes. The complete portal renderer installs each window's active tab and restores the focused window after drawing, so the reported permanent loss of window selection was unconfirmed. A middle-button pan could leave the toolbar pointing at another tab during rendering. The shell now asks the host about that press before installing a temporary render tab. Only the previous pass's actual drawing area for that pane can opt in. Other views, links, navigation and toolbars retain their previous handling.
- Reconciled matching physical shortcuts with resolved clipboard events in either order. Cancel a pointer drag when its surface disappears, loses ownership or enters a conflict. Keep typed text and committed path points. The warning menu stays usable at 360 × 475 during a conflict. Hover and release share the reasons a drop is blocked. A rejected tab drop cannot trigger an address lookup, move or split. Dropping images into an inactive pane starts its writer without activating that pane.
- Local file progress no longer consumes layout space or causes temporary camera writes. Recovery schedules pending selection writes. A named limit bounds simultaneous scene opens and allows remaining panes to proceed as slots become available.
- Scoped Clippy, 22 portal tests and 56 desktop tests passed. Assertions cover shell selection while rendering, stale hit regions, secondary windows, conflicting drag releases, hidden editors, blocked drops, unchanged layout during a file job and retrying a damaged original during a conflict. The desktop clipboard was untouched.

### Release idle scenes without discarding the current task

- Finished checking the fourth Neon review's refresh and eviction findings. Keep export settings, the History choice, tool state and undismissed errors in memory when reloading a clean scene. Release its scene index, loaded revision and background reads. A window waking up after 45 seconds of inactivity keeps its visible drawing. Restarting CT resets these temporary choices and retains the persisted document history and viewport.
- Ordinary windows check metadata on focused frames. They skip minimized windows and no longer set a repeating timer. Windows deliberately launched with `--background-size` retain the three-second refresh for external semantic commands. A new scene and a completed local write defer the next check. A stale size-only update rechecks immediately. Update the cached Overview row from the writer and use the same chronological sort as the store.
- Scoped Clippy, 108 document tests and 57 selected desktop tests passed. Five egui passes per mode showed no scheduled repaint for idle desktop and minimized windows. The background window requested a repaint within three seconds. Tests exercised external updates, intact error messages, selected tool, revision and export form after eviction. A debounced camera write updated the displayed row without requesting another inventory read.

### JSON Canvas cards, connectors and captions

- The official JSON Canvas sample exposed overlapping paths and Markdown spilling outside a card. Editor, Overview, History, PNG and SVG now share text positions and the same node-side tangents. Imported groups get selectable headings. File and link cards are inert. Shortening simple Markdown list links affects the preview only. Enter shows the source. Edits to a text card replace both its Excalidraw text and its JSON Canvas extension while preserving its box. Ports still connect after a text change.
- Press Enter on a group or connector to change its caption. The CLI uses the same `set_text` action. Empty captions remove the optional label. Edges use the same distance-based midpoint and mask as bound arrow text. A regression picks the caption away from the line and tracks a drag. The original sample and a vendor extension at the maximum unsigned 64-bit value survive an Excalidraw round trip.
- Scoped Clippy, 111 document tests and 58 selected desktop tests passed. The rebuilt CLI passed `./tools/verify-canvas.ps1` with seven healthy drawings, including a single undo of two caption edits. `./tools/review-canvas.ps1 -JsonCanvas -Sizes 1420x860,980x650` captured the original and a separate edited copy. Both exports had five nodes and one edge with identical Markdown. Reviewed the 47% small layout, the large editor and the edited PNG. The edited SVG parsed with 12 text elements.
- CT does not render general Markdown, follow links or load group background files. External editors can drop extension records. The ordinary file import keeps companion images as file cards. A separate, explicit import of CT-exported companion images is the next step.

### Opt in to portable JSON Canvas images

- Ordinary import, Overview drops and folder scans still treat all file nodes as inert references. **Import with images** in Overview and Folders uses the same operation as `ct excalidraw import DRAWING.canvas --with-assets`. It looks up only the content-addressed files referenced by nodes in the matching sibling `.canvas.assets` directory. It never enumerates that directory. The folder stays open during the import. Links, junctions, Windows reparse points and online-only items cannot serve as companions. Both filename digest and image type must match.
- Each distinct image is decoded once during import and copied into CT with its original encoding. Matching elements share the managed asset. CT can re-export to another basename and import again with the new companion folder. File nodes without a matching CT name, subpaths and URLs stay inert. Copy both pieces together under the original names. A failed import can leave unreferenced managed assets but does not publish a partial drawing.
- Scoped Clippy including the entrypoint, 113 core and 59 selected desktop tests passed. A headless test clicked ordinary and companion import in 460- and 920-point views. Coverage includes the public JSON Canvas sample, Unicode filenames, shared alpha rasters, registry icons, transfer through Excalidraw, retained edge and vendor data, missing and tampered originals, traversal-like names and a Windows junction.
- Rebuilt the debug executable and passed `./tools/verify-canvas.ps1` in a new profile. Nine healthy drawings remained available alongside the intentionally damaged entry. The second JSON Canvas export had six nodes, one edge and three originals, including two uses of one GIF. The test checks source digests, element IDs and the new paths. It also verifies that the junction fails at the directory check.

### Neon review of JSON Canvas, labels and icon insertion

- Reproduced a lost binding when moving an imported connector. JSON Canvas edges now follow the selected endpoint nodes, even when the selection also contains the edge. Moving the edge alone explains how to reposition it. An absent Excalidraw binding can be projected from a preserved edge. This also works after another editor drops the top-level CT marker. Duplication already remapped both endpoints. Added a regression that verifies the new IDs.
- Dragging or resizing a JSON Canvas node at fractional zoom rounds the gesture to whole world units before preview and commit. Explicit CLI coordinates remain exact. Import rejects rectangles whose positions or extents would change under conversion to editor coordinates. The test includes exactly representable values above the usual safe integer range. Invalid CT extension records and unusable style metrics fail explicitly. Malformed optional application state and unrecognized arrow bindings are retained with a warning.
- The card preview keeps a grapheme-safe prefix on compact cards and understands CRLF list links. Rotating a card no longer causes subsequent text edits to leave stale source wording. Reuse the bundled font faces and character maps for text layout and PNG rendering. Avoid remeasuring a translated caption. A label can be cleared with Enter and restored through Undo. Quoted empty paths stay in the dialog. The icon list renders visible rows, follows the keyboard and reports preview errors.
- Verified the remaining review concerns against source. The pinned egui painter intersects its parent clip rectangle. The PNG writer validates positive dimensions before rounding up. An imported JSON edge cannot also own ordinary bound text. The icon registry uses embedded data. These paths needed no proposed workaround.
- Scoped Clippy, 118 document tests and 62 selected desktop tests passed. Headless input now checks the preview against a saved JSON Canvas resize, clears and undoes a label, scrolls the icon picker to the last row on a small display and inserts the exact registered Storage account SVG with Alt+Q and `strg acct`.

### Measure portable transfer and the first open without previews

- Added [measure-canvas-transfer.ps1](../../tools/measure-canvas-transfer.ps1) for real CLI processes using the three synthetic review drawings. Each run uses fresh temporary destinations. It checks byte-identical re-export, managed reopens, discovery of just the exported files, selection copies to empty libraries, fresh element IDs, the copied bytes and one undo then redo of each paste. The owner's clipboard is untouched.
- A borrowed Facet view now shares the source buffer across discovery, scene import and the selection reader. Retain ordered opaque fields after detaching originals. The pinned Facet BTreeMap requires static values, so only the temporary view uses a HashMap. A regression checks that the index, data URL and ordinary unescaped payload point into the input. Wrapped base64, unsupported URLs and unknown metadata stay covered. Stream output fields with an explicit final flush. A short destination must fail.
- The first change reduced memory while a 64-image import took 1.93–2.08 s versus the initial 1.71 s. In four local timing probes the separate file-record and metadata scans cost 263–357 ms. Reading both map levels together took 134–177 ms. With that change, two full CLI imports took 1.42 and 1.62 s. This is a small debug sample with varying storage latency. The more consistent change was in process memory.
- Measured Windows process working sets include CT startup. The table uses the last complete transfer run. Peaks are the process high-water marks sampled every 10 ms. CSV also includes CPU and sampled private memory. The managed records below exclude the separate original assets and disposable previews.

| 4K images | Portable bytes | Managed scene bytes | Import wall ms | Import peak MiB before → after |
| --- | --- | --- | --- | --- |
| 1 | 1,265,091 | 973 | 231 | 64.0 → 63.1 |
| 16 | 19,834,600 | 12,484 | 637 | 102.4 → 81.9 |
| 64 | 79,386,838 | 49,354 | 1,421 | 217.9 → 138.4 |

- Discovery over the three files fell from 213.0 to 136.1 MiB. Reopening the largest scene via `show` took 215–240 ms in three processes at about 61 MiB. Export took 759 ms at 66.9 MiB. Pasting the selection to another library took 1,593 ms at 138.3 MiB. Both versions emitted the same three file hashes. This check applies to the canonical synthetic exports. Arbitrary vendor documents need not retain whitespace, field order or base64 padding.
- Extended the ignored egui benchmark to import each portable file into empty storage and repeat in a fresh egui context. With three readers, 16 images took 3.16 s to fill the first view, then 63 ms on reopen. At 4.234% the first of 64 arrived after 626 ms, half at 6.41 s and all at 12.46 s. During that load CPU p95 was 1.73 ms per frame. Reopening took 77 ms with zero source decodes. The original pasted canvas fit in 54 ms at 1× and 179 ms at 2×. These headless debug timings include tessellation but exclude GPU presentation and OS clipboard latency. Investigate the first-open cost separately from the already responsive cached path.
- Scoped Clippy, 118 document tests and 62 selected desktop tests passed for the borrowing change. Repeated the document checks after combining scans. The rebuilt CT CLI passed `./tools/verify-canvas.ps1` including the real Windows junction cases, wrapped clipboard data and the public JSON Canvas fixture.

### Fill a cold portable drawing on a multicore desktop

- Profiled a 64-image, 79,386,838-byte portable scene at 4.234% in isolated debug test processes. Each started with an empty disposable library and a fresh egui context. Timings start at first paint after import. Each pass read and decoded 64 originals exactly once, then submitted 9 MiB. A temporary reader-count probe ran 3, 6, 8, 12, 8, 6, 3 workers against the same verified input. The retained benchmark runs the production policy.
- Three readers took 12.10–12.11 s at 131 MiB peak process working set. Six took 6.92–6.99 s at 233–235 MiB. Eight took 5.32–5.41 s at 304 MiB. Twelve took 3.93 s at 434 MiB. More parallel work shortened the wait but increased both memory and total CPU time.
- Keep three general readers and scale to one reader per four logical CPUs for small previews, up to eight on this 32-thread machine. Each extra worker may read a cached level or a PNG whose encoded bytes plus estimated source pixels fit in 40 MiB. Five such slots add at most 200 MiB of estimated source buffers. Codec scratch space, resized images and textures are separate. Inspect actual PNG dimensions in the same buffered read, verify the original digest before decode and use a regular slot for larger or unrecognized data. Never reject an import based on the preview allowance.
- Two isolated runs of the adaptive policy reached first image at 692 ms, half at 2.84 s and all at 5.52–5.55 s. Peak process working sets were 303.8 and 306.3 MiB. Cold CPU p95 was 1.78–1.84 ms and warm p95 0.49 ms per frame. CPU measurements include tessellation and exclude GPU presentation. Cache repair and rejection of modified originals are regression tested.
- The retained benchmark filled 16 unseen images in 1.40 s, 64 in 5.52 s, then reopened 64 in 50 ms without original decodes. A prepared 64-image fit took 45 ms at 1× and 131 ms at 2×. A 116-frame zoom moved without any reads, uploads or missing frames. Split-pane pressure peaked at 123.078 MiB of texture storage and 8 MiB of submissions per frame without evicting neighbors. Scoped Clippy, 119 document tests, 62 desktop tests and both ignored rendering benchmarks passed.

### Follow the upstream loader and preserve more JSON Canvas edits

- Neon’s sixth read-only review highlighted a difference between Excalidraw’s declared file map and its tolerant loader. Checked `packages/excalidraw/data/blob.ts` at `82d5847e5`. Preserve absent, null and empty maps through saved revisions. Pasting the first image writes exactly one map. The same three inputs can be pasted as elements. Use a default title when the name before a compound extension is blank.
- Reuse the native paint parser to convert opaque shorthand and named stroke colors to RGB. Retain untouched presets and unknown values. Ask for lossy conversion before dropping transparency or an unrecognized edit. Reject nonfinite coordinates even during rounding. Read edge fields from the original custom data without reserializing the record. Share extension parsing across selection copy, editor and conversion.
- Verified the review’s proposed extra bound-label branch is unreachable. The card editor owns captions, `can_label` excludes JSON edges and groups, and selection and label resolution use that gate. Reference cards reject text edits. Translation validates both coordinates before committing a paste. The export settings own output geometry shared by the preview and renderers.
- Scoped Clippy and 122 document tests passed, including the upstream embedded PNG under four filenames and changed strokes on the public JSON Canvas sample. Further review items cover companion file handling, revision records and cancellation.

### Validate stored image records before exposing a revision

- Split the persisted image record from its domain value. A validating Facet proxy preserves the existing field names and digest representation. A live asset now has one base64 source, one opaque URL, or metadata only. Only decoded image bytes are eligible for a texture. Clipboard ID collision handling changes the ID without granting mutable access to the payload.
- A temporary library test writes an image, removes the newer opaque field, reopens the old revision, exports and imports it, and compares the source scene. It also preserves an inline legacy opaque URL. Missing prefixes, conflicting sources, invalid prefixes and ambiguous inline/external URLs fail while opening the scene. Scoped Clippy and 123 document tests passed.

### Check companion locations while a drawing is in use

- Checked Rust's Windows file type implementation and the Win32 sharing and reparse flags. Windows name surrogates include junctions. Local sync files can have the same reparse attribute without being links. Keep the no-follow open, reject name surrogates and files marked for recall, and check the identity of a local filtered file before reading it normally. Ordinary file sharing allows another editor to keep the drawing or image open. The folder stays held against rename. Recheck folder identity using `same-file` before reading each original. Unix uses the pinned directory with `rustix::fs::openat`, no-follow and nonblocking flags, and device/inode checks. Both dependencies were already locked.
- Continue comparing the full resolved discovery path exactly. Windows can host case-sensitive directories. A changed path needs a fresh selection. Discovery skips nested links, including files, as documented in the guide. Ordinary imports still keep JSON Canvas file nodes inert.
- Scoped Clippy and 124 document tests passed. A held writer no longer prevented import on Windows. A different directory with the same basename and identical contents was rejected. Exporting and reopening a duplicated image retained its new ID and position, shared file bytes, and the original edges. The rebuilt CT CLI passed `./tools/verify-canvas.ps1`, including actual NTFS junctions. Windows tests use local synthetic files only. No live sync provider was accessed and the Unix branch has not been run on this host.

### Cancel a tracked import without stopping the whole window

- Read the pinned `teamy-cancellation` scope implementation. A blanket write deferral did suppress checkpoints during decode, as Neon reported. The reflected CLI operation now admits the blocking job under a linked child scope. Its read/write declarations, account choice and registry path are unchanged. Each write owns its synchronous completion boundary.
- Check cancellation after reading the scene, between source images or selection records, and before publishing any prepared drawing or paste. Protect a single content-addressed original at a time, then the atomic head update. A completed original can remain unreferenced if a later stage stops. Files selected for import are read-only. CLI file-image decode and edit preparation run before write admission. The registry macro owns its imports.
- Desktop imports use the tracked job's child, so canceling one task does not stop the window. Keep the result sender on the blocking worker through any already-admitted write. The headless test cancels one job via the actual app work tracker, confirms that no document was added and the source is unchanged, and reimports successfully in the same library. Existing close, recovery and image tests still pass.
- Scoped Clippy, 125 document tests, 63 selected native desktop tests and three entrypoint tests passed. File export and delivery of a copied selection are still single protected operations here. Separate their expensive preparation from final publication next.

### Stage exports before publishing any files

- Verify each original and flush the temporary files beside the destination before creating the JSON Canvas companion folder. Close each handle after staging. Publish the drawing last and never overwrite a destination. A damaged second original used to leave the first file and folder behind. A regression now checks an empty destination on failure, a successful retry and no replacement of an existing export.
- Allow cancellation between image files, layers and PNG bands. Protect the final create-only publication in both the desktop and CLI paths. For a file cut, prepare the selection outside the protected operation and commit the removal only after delivery succeeds. A failure racing the final multi-file renames can still leave some originals. Report their folder and keep those files.
- Nightly formatting, scoped Clippy, 127 core tests and 63 selected desktop tests passed. The tests cancel before publication of each format and try the same filename again. They also verify that a canceled cut leaves the source revision and file destination untouched. These are in-process cancellation tests, not a power-loss simulation.

### Enlarge the saved viewport in Overview

- Show the saved zoom beside each drawing. Hovering over its thumbnail paints the same area at a larger scale. In narrow layouts keep the date on a separate line. Normal table rendering uses visible row indices directly. A title search keeps the matching indices and avoids a second scan per result.
- The filtered-table test draws two labels, one far outside a saved 125% viewport. Only the in-view label appears, in both the row and the larger hover preview. The editor viewport stays unchanged. Scoped Clippy and 64 selected desktop checks passed.
- Ran `./tools/review-canvas.ps1 -ImageBenchmark -Sizes 1640x900,980x650` against the rebuilt debug executable. Visually compared the fitted Overview with the final saved views. The 64-image drawing showed the four-image junction at 100%, the 16-image drawing stayed fitted, and the single image showed its chart detail at 100%. Both runs also verified the saved centers, zoom levels and viewport sizes via the CLI. The 64-image test measured 44 / 126 ms to load the cached fitted views at 1× / 2×. Headless CPU p95 was 0.384 / 0.349 ms when warm. All 116 transition frames ran without further reads, missing textures or uploads.
- Before these display changes the rebuilt CLI at `0a06ce41` passed `./tools/verify-canvas.ps1`. The 1, 16 and 64 image transfer test preserved portable file hashes, image bytes and undo/redo behavior in a separate library. The largest portable export took 812 ms and the import took 1.31 s with 138.22 MiB peak process working set. Three managed opens took 226–264 ms including startup.

### Keep staging space when several 4K views rejoin

- Neon raised an upload starvation risk in its read-only review of `0a06ce41`. Reproduced it with four 3840 × 2160 sources opened separately, then viewed together with a small fifth image. Inactive cache entries had occupied the staging reserve. At 133,079,040 resident bytes the first replacement could not fit. After 20 seconds and 1,290 frames the fifth image was still missing.
- Keep 120 MiB for completed images. At most 8 MiB of staging can overlap the specific level being replaced. Only evict nonvisible entries. An unexpected admission failure now releases its partially uploaded bands and uses the normal image retry notice instead of requesting the same frame indefinitely. The existing band splitter already accounts for borders within the frame allowance.
- Reran `cargo test --quiet --locked --offline -p cloud_terrastodon_ui_egui --lib -- canvas_benchmark::pressure:: --ignored --nocapture --test-threads=1`. All five sources were visible in 48 frames (713 ms including 20 idle checks). Resident and peak use were 104.264 MiB and the largest frame submitted 7.992 MiB. Idle reads and uploads were zero. The six-source split case peaked at 123.078 MiB and evicted no visible neighbor. Scoped Clippy and 64 selected desktop tests passed.

### Render only the visible part of SVG images

- The next two validated findings from the Neon review concerned oversized SVG sources and inconsistent backgrounds. A 32 × 12,000 source failed even in a 48 × 32 viewport. A cropped second case failed for the same reason. An unsupported background string gave a dark SVG and a white PNG.
- Render vectors in the intersection of their rotated crop and the current PNG strip. Apply the clip and group opacity once, with the same center of rotation for both axes. This removes the single-axis cutoff and avoids allocating the uncropped raster. The projection reports an unsupported background and keeps the original header for editable exports.
- The PNG and a rasterized copy of the actual SVG agree on the red and blue regions of the tall source, asymmetric crop, mirroring, rotation, opacity and surrounding white. The SVG test enables only generated data URLs. Production SVG imports still do not resolve links. A translucent background preserves its alpha. SVG output now buffers writes and reports failed final flushes.
- Checked the review's additional label alignment concern against `CanvasElement::read` and `text_align`. Only a text element may own alignment metadata. Inline JSON Canvas captions already start from their own bounds. Scoped Clippy and 131 regular document tests passed.

### Stream screenshot rows across PNG export strips

- Full-size, integer-aligned, uncropped non-interlaced RGBA8 screenshots now keep a PNG reader between 64 MiB output strips. The reader copies opaque spans and composites translucent spans with the usual rounding. It checks cancellation and validates the remaining rows even when the viewport clips the image. A separate 64 MiB estimate covers retained compressed input, decoder state and scanlines. Resampled, rotated, animated, other-format and over-budget inputs use the general renderer, which can decode once per intersecting strip.
- Repeated `./tools/measure-canvas-transfer.ps1 -ReviewRoot <review-directory> -StaticExports -Verbose` on the same synthetic drawings in Windows debug builds. For 1, 16 and 64 distinct 4K screenshots, PNG wall time changed from 3.23/54.34/245.75 s on 03672ec7 to 1.22/13.77/53.90 s. Peak process working sets were 95.30/154.78/135.36 MiB, previously 126.50/181.24/188.98 MiB. The 64-image PNG was 31,428 × 17,988 pixels, 60,718,389 bytes. SVG took 0.70 s for 64. All six PNG and SVG SHA-256 digests matched the earlier output. These are local single runs, including process startup.
- All 133 core tests, scoped Clippy and the real CLI smoke script passed. A pixel comparison checks six strip heights, overlapping transparency and one source read per screenshot. A damaged row below a visible crop still fails export.

### Recover interrupted saves and report unobserved failures

- Followed the Neon review of 0a06ce41 into CT's task tracker. Before the fix, a deterministic current-thread test cancelled an admitted writer before its factory ran. Normal close remained on Saving with no live writer. A second test showed that an error after the UI receiver was dropped disappeared on shutdown.
- The queue now has an owner from submission until it goes idle. The owner releases state and wakes the editor on cancellation, including before the first poll. A locally edited drawing offers recovery in a new copy. An interrupted command with no unpublished edit shows a notice and can be retried. Each dispatched mutation finishes independently. Waiting for an image and starting later actions remain cancellable. Undelivered errors reach the tracker. A file error already delivered to a live editor stays recoverable there.
- All 11 lifecycle tests passed, including an in-progress cut followed by a cancelled paste, retry after cancelling a pending image, and exact recovery with the original unchanged. Repeated the five cancellation and lost-receiver cases 12 times on Windows. Scoped Clippy, 133 core and 68 desktop tests passed. The UI controls and file drop handlers already gate operations while a library job runs. These tests use synthetic inputs and real tracked tasks, without touching the OS clipboard.

### Keep explicit nulls through canvas interchange

- Both new regression cases reproduced an import failure when an Excalidraw element carried a null `ctJsonEdge` or `ctJsonNode` extension. An absent or null extension now contributes no graph data. The stored value and unrelated custom properties survive edits and clipboard operations. A malformed non-null graph record still produces a diagnostic. Excalidraw export also warns about JSON Canvas references when the drawing contains cards or edges but an external editor omitted its header.
- Scoped Clippy and 135 core tests passed. Verified loss opt-in on plain shapes, preservation of nulls and a 64-bit extension through copy, paste, duplicate, export and re-import, and independent connections after duplicating and moving the pinned JSON Canvas sample.

### Validate placement before storing assets

- Reproduced the coordinate concern from Neon using four real CLI calls in one new drawing. A NaN paste destination, zero-width PNG and icon, and an infinite image coordinate all returned errors on the earlier binary. Three files were still written to the asset store. The rebuilt binary reported the invalid coordinates or width, left zero asset files and kept revision zero. The fixture verifies those failures before normal image insertion.
- Resolve optional coordinates against the saved center and reject nonfinite points before CLI source reads. Validate the full placement before saving images and registry SVGs. Prepared pastes now commit the exact original preview bounds without reconstructing the center and aspect ratio. The clipboard rejects nonfinite placement before extracting originals. A disk or conflict failure after a valid placement can still leave an unreferenced original.
- Passed 137 core and 68 desktop tests, scoped Clippy including the entrypoint, and `./tools/verify-canvas.ps1` in a new local profile. The tests cover partial coordinates, overflow, a zero-height result after floating point underflow and successful retry after rejected clipboard coordinates.

### Keep progress steady during a 64-image paste burst

- Previously the first 32 saves could take 22.12–23.01 s of the 22.52–23.43 s burst. Reproduced a later image overtaking the pending capture. Keep a queued encoder's position when preview capture wins. A per-drawing handoff admits the next preparation once its predecessor owns a slot, including cancellation before the worker starts. Three encoders and one extra preview capture remain available.
- Scoped Clippy and all 70 regular desktop canvas tests passed. Fresh headless processes ran `-PasteBurst -Counts 1,16,16,16,64` with distinct 3840 × 2160 sources, motion, tessellation, matching textures, durable revisions and reopen checks. At 100% the single paste appeared in 54 ms and saved in 0.97 s. At 25% the 16-image runs saved half by 3.06–3.21 s and all by 5.57–5.85 s, with p95 CPU frame time 1.46–1.60 ms.
- At 12.5% the 64-image run queued in 1.32 ms and first showed an image in 61 ms. Half saved in 11.12 s, all in 21.83 s. Across 1,370 frames p50/p95/p99 were 1.22/1.90/2.86 ms, one frame took 31.55 ms. Submitted 11.25 MiB overall, at most 0.42 MiB per frame. Peak texture residency was 2.36 MiB and peak process working set 168.86 MiB. This excludes clipboard capture and GPU presentation.
- The separate debug CLI transfer check passed for 1, 16 and 64 images. All six PNG and SVG hashes matched the earlier export run, including the 64-image PNG in 51.90 s.

### Keep outstanding work visible through close

- Reproduced three issues from Neon's review. Polling between two submissions evicted one of two previews. Shutdown returned before a cancelled blocking job had finished, losing its late error. An otherwise idle editor requested another frame after 103 ms while a save was pending.
- Account for local and submitted pastes and commands separately. Have workers wake the root window on progress and completion. Use required cleanup only to join a dispatched blocking worker. Its own operation still observes cancellation before publication. Report a poisoned writer lock and log undelivered image errors.
- Scoped Clippy and all 73 regular desktop tests passed, including the three new regressions, cancellation before publication, protected cut completion and tab close. The tests use temporary libraries and an egui context.

### Use the actual image footprint when choosing detail

- A new test reproduced an 8192 × 128 source reduced to 4096 × 64 on a device reporting an 8192 limit. The device side and the maximum row width that fits with two neighbors now set the upper bound. The planner still uses the preview's real aspect ratio and overlapping band bytes to fit the working set. Portrait and landscape panoramas reach native resolution at 8192 and respect the lower 4096 device limit.
- A second regression queued an unnecessary shrink after leaving a crowded overview. Withdraw the pending replacement when current detail once again meets demand. The original texture ID stays live and no new upload is needed.
- Scoped Clippy, 75 regular desktop tests and both explicit pressure tests passed. Six visible sources peaked at 123.08 MiB, 8 MiB submitted per frame at most, with no neighbor evictions. Five rejoined views settled in 529 ms with zero further reads over 20 idle frames.

### Paint a filtered overview beside native detail

- The narrow 64-image capture exposed dark, jagged strokes on the four previously enlarged screenshots. A regression inspecting tessellated mesh IDs reproduced both a 10% overview and a 100% pane sampling the same 1280 × 720 texture. A filtered 128 × 72 level now serves the small view while the other pane preserves its native ID.
- Collect resolution demand while painting instead of traversing the scene a second time. Keep at most one filtered overview per asset, reuse matching earlier views, request uncached levels after motion settles and release supplemental levels before primary images. All levels and partial uploads share the existing 128 MiB budget and 8 MiB per frame upload allowance.
- Scoped Clippy and all 76 regular desktop tests passed. The split-view regression accounts for one 512-pixel preview, one 4K upload and one 36 KiB thumbnail, followed by 12 frames with zero uploads. In the explicit six-source pressure test the optional 1 MiB texture yielded to full detail. Peak residency was 123.08 MiB, settled usage 119.34 MiB, no visible neighbor eviction or idle reads.
- The real debug `-ImageBenchmark -Sizes 1640x900,980x650` run used 64 distinct 4K screenshots. A prepared fit at 4.23% was ready in 55 ms at 1× (9 MiB) and 127 ms at 2× (36 MiB). Warm CPU frame p95 was 0.343 and 0.359 ms. The 116-frame zoom sweep reached p95 0.455 ms and max 0.581 ms with zero missing frames, reads or uploads. Timings include tessellation and exclude GPU presentation. The same portable drawing without generated previews took 5.34 s to display all 64 originals on first open. Reopening took 53 ms and decoded no originals.
- Reviewed the offscreen CT captures. The upper-left four screenshots now match adjacent tiles after zooming back out at 980 × 650. The saved Overview shows the two chosen detail crops next to a fitted drawing. The script also checked persisted centers, sizes and zoom at both window sizes.

### Keep native PNG rows aligned at fractional coordinates

- Confirmed the additional source read flagged by Neon. At zoom 10, a PNG starting at 0.1 with height 1.1 fills exactly rows 1 through 11. In world units the lower edge can round past 1.2. Project the bounds once per strip and use the reader's own half-open pixel interval. Five strip heights now read the source exactly once.
- A zero-size or extremely narrow vector could fail the entire PNG export. Skip images with no drawable area in both static renderers. Editable PNG and SVG metadata still round-trip to the same document. Dedicated tests also checked that rectangle and arrow labels use their own bounds. Both SVG anchors and rendered glyph pixels were already centered.
- Core Clippy and all 140 regular document tests passed. Rebuilt the real debug CLI and compared full-resolution exports on the same 1, 16 and 64 screenshot fixtures. All six SHA-256 receipts matched earlier results. The 31,428 × 17,988 PNG took 55.17 s with a 135.38 MiB peak working set.

### Interpret retained JSON nulls consistently

- Reproduced a false unrecognized-binding warning by constructing an arrow whose retained JSON values include whitespace around `null`. Normal parsing can already remove this surrounding whitespace. The regression exercises the raw transport boundary directly.
- Share the token check between owned fields and borrowed image maps. Cover optional bindings, groups, labels, background, crop and mirror settings without normalizing the original data. The duplicate and clipboard test verifies all four explicit null relationship fields survive without warnings. Scoped Clippy and all 141 regular core tests passed.

### Reject invalid icon and placement arguments before opening a drawing

- On a nonexistent drawing, a missing head file used to hide an unknown icon, nonpositive image widths and non-finite coordinates. Validate those CLI fields through the same Facet proxies as offline JSON. Exact keys come only from the linked constructor and artwork registry. Fuzzy queries remain separate.
- Four entrypoint tests, 144 regular document tests and 76 headless editor tests passed, including negative and fractional coordinates through the registered Figue parser. Scoped Clippy passed. The rebuilt executable returned placement or key errors for all five originally misleading commands. `tools/verify-canvas.ps1` passed against a fresh nine-drawing profile, rejecting the same invalid arguments with both existing and missing IDs and preserving the asset directory and revision number.

### Preserve detail while an obsolete downgrade is pending

- Reproduced the case from Neon's review where a 2,048-pixel resident image had a pending 256-pixel replacement, the neighbors disappeared and the user requested native detail. Before the fix the queue kept the shrink. A non-shrinking frame now accepts only improvements over the resident level. A pressure replacement must fit in the per-frame reserve.
- The headless fixture checks an immediate new request and just one additional publication, at 2,560 × 1,440. A separate import with zero-area and screen-collapsed elements previously queued an image read. Now it requests none. All 78 regular headless canvas tests and both larger pressure tests passed. Six sources in split panes peaked at 123.078 MiB with up to 8 MiB uploaded in a frame and no neighboring evictions.

### Keep late paste failures visible after close

- Held a synthetic clipboard capture until its editor was dropped. The failure used to vanish from the work tracker. Deliver paste jobs through the same policy as file jobs. A live editor owns ordinary errors, the tracker receives undelivered failures, and cancellation is acknowledged through both paths.
- Share the waiter on the previous paste without consuming its gate before tracker admission. The next paste can still start on the first free capture or encoder slot. No real clipboard was involved.
- The three formerly failing regressions, all 78 regular headless editor tests and scoped Clippy passed. A repeat with 64 distinct synthetic 4K captures at 12.5% zoom submitted in 1.19 ms, first appeared at 58 ms, half saved in 11.11 s and all saved in 22.03 s. Of 1,375 headless frames one exceeded 16.67 ms. CPU p95 was 2.17 ms and maximum 30.60 ms, excluding GPU presentation.

### Reuse transformed image work across PNG strips

- The new fixture with two rotated mirrored crops and a vector originally read the three sources 64 times at a one-row strip height. It now reads each once in the same 1,536-byte retention allowance, releasing the first bitmap before the next one. Heights 1, 3, 8 and 11 produce byte-identical PNGs with and without reuse.
- Keep premultiplied, cropped and downsampled pixels for the fallback compositor. Retain verified vector bytes while reparsing the tree per strip, since the tree's memory cost is unknown. All three paths share the existing 64 MiB retention allowance, separate from the working strip and transient decoding. Oversized layers can still be read again to bound retention.
- All 145 regular core tests and scoped Clippy passed. Run `cargo test --offline --locked -p cloud_terrastodon_excalidraw --lib -- measure_transformed_4k_export --ignored --nocapture --test-threads=1`. A 4K image at 83% opacity and 0.061 radians in a 4,096 × 2,560 view uses the 128-row strip height of a 32,768-pixel-wide export. Three debug runs measured 20 reads and 10.68, 11.25, 10.88 seconds without retention versus one read and 6.63, 6.71, 6.57 seconds with it. Every pair matched byte for byte. Timings cover compositing and encoding into a digest, excluding destination I/O.

### Separate publication from image caching

- Moved shared create-only staging, publication and cancellation deferral out of the image cache and document store into `canvas_publish`. Audited both atomic callers. Revision and head writes explicitly flush file contents before publication. Rebuildable previews only require atomic visibility. Exports still sync and publish without replacing an existing file.
- Scoped Clippy and all 145 regular core tests passed, including interrupted publication, collisions, image recovery and revision history.

### Require cancellation throughout canvas export

- Consolidated `CanvasStore` export into one operation taking the caller's scope. CLI, egui and test callers now use that same path. Static rendering and each streaming row require a scope. Protected publication begins only after successful staging.
- A streaming sink requested cancellation after 64 KiB of actual PNG data. The encoder returned a cancellation and never opened the following layer. Existing tests still verify cancellation before publication leaves each of the four destination types available for retry. All 146 regular core tests, 78 regular headless editor tests and scoped Clippy passed.

### Use the same pixel interval for PNG strip entry and release

- The review's example assumed that rectangles touching an edge do not intersect. CT includes that edge. Reproduced the reverse case, where a rotated vector was reopened on a strip that merely touched its lower bound. Unrotated pixels and rotated coverage now each use a single half-open interval for both entry and release. Charge the capacity of retained bitmap and vector buffers.
- A 90° vector ending exactly at the boundary now reads once at strip heights 1, 2, 4, 8 and 16. Previously the one-row fixture read twice. All 147 regular core tests and scoped Clippy passed. The transformed 4K pair still matched, at 11.21 seconds without reuse and 6.73 with it.

### Pass validated input through placement

- Pass typed coordinates and widths from the CLI into view and image placement. Raw geometry is still checked for overflow or height underflow after calculating the aspect ratio. Identify the failed icon projection in a registry error.
- Rebuilt CT. The full isolated CLI smoke test now matches each argument failure to its own diagnostic on an existing and a missing document. All 147 regular document tests, 78 headless editor tests and scoped Clippy passed.

### Edit an inert resource reference

- Insert an ordinary Excalidraw text element with `customData.ctReference` and the complete `originalText`. CT lays out a card separately from the interchange record. Tab drops leave the original tabs alone. A long or shortened address is editable in full by double-click, Enter or the typed `set_reference` action. Imported JSON Canvas file and URL cards remain inert and read-only.
- An address must be one nonempty line. Reject JSON numbers even though the pinned Facet String proxy accepted them. Keep text and metadata from other editors intact if their wording has diverged. On Enter without a submittable value the active field now keeps keyboard focus.
- Verified all 151 active document tests, 79 headless editor tests and Clippy across the four touched packages. Included the prior focus failure, cancel, undo, duplicate, soft wrapping, conflicting text, foreign fields, tab ownership and editable Excalidraw, SVG and PNG round trips.

### Exchange inert resource cards

- Carry an address as the full text of a standard JSON Canvas text node. The optional `ctResourceReference` boolean distinguishes a card from ordinary writing. It is recognized only on a text node with a valid single-line value. Preserve unfamiliar extensions and leave malformed markers and file or URL nodes alone. Updating the address synchronizes its two format records. A stale address blocks an unqualified JSON Canvas export.
- The real CLI fixture now checks number and line-break rejection, revision count, undo, redo, node ID, metadata, and reimport. The script passed with eleven readable drawings and one deliberately damaged head. All 153 active core tests and scoped Clippy passed.
- `./tools/review-canvas.ps1 -References -Sizes 1420x860,980x650,760x550` captured the new reference and icon fixture with its corresponding Overview at 100%, 91% and 56%. The first captures showed two-line text sitting above the badge center. Center the whole text block and use the insertion font size for a horizontal reference card. A regression checks both measurements.

### Preserve the exact JSON token around optional fields

- Verified another Neon finding with a failing transport-level test. A nonbreaking space around a null token could cause retained data to be treated as absent. A separate test reproduced a padded `true` token ignoring an element lock. These use exact retained JSON values and do not assume the file decoder accepts malformed JSON.
- Recognize only the four whitespace characters in RFC 8259 when comparing tokens, consistently for the borrowed file map, retained fields, lock, fixed text width and resource markers. Keep the original bytes in storage. Both regressions and all 155 regular core tests passed with scoped Clippy.

### Match native text layout to the measured document face

- CT uses Allo for portal controls. Measuring addresses in Ubuntu Light and painting them in Allo left only 2.40625 units of a 14-unit right inset on a real card. Reproduced with CT's installed typography in headless egui.
- Keep the portal theme and its fallback faces. Drawing content uses the same built-in primary face as the world layout and PNG glyphs. Resolve the family lazily once per surface containing visible text. The original failing example fits at 56%, 91%, 100% and 200% on 1× and 2× displays.
- Rebuilt the debug executable. Visually verified the corrected spacing in the 1420 × 860, 980 × 650 and 760 × 550 CT background windows. All 80 active headless canvas tests, 27 shell and typography tests and scoped Clippy passed.

### Keep edited prose separate from reference metadata

- Neon review `89101385` flagged two ways a stale JSON Canvas marker could turn writing into a card. Both failed before correction. Editing a marked multiline node into ordinary prose and intentionally exporting conflicting visible text now strip the active marker. An untouched multiline record and unrecognized strings, objects, false flags or unrelated metadata survive.
- A third failing example showed that an imported 32-unit-high address formatted like a Markdown list link received the Markdown preview. Short native and imported references now show literal text. Verified repeated internal spaces, preserved address and disabled free-text editing. All 157 active core tests and scoped Clippy passed.

### Keep inspected reference state consistent and surface edit errors

- Moved the file, URL and CT target fields into one validated Facet value. Consumers can only get a CT address from the verified projection. The flattened inspection JSON still round trips mixed reference types. Invalid combinations fail during decoding.
- The executable showed only the generic action-array error for invalid addresses. Figue displays the outer message. Include the field diagnostic there while retaining its original cause. The smoke test now checks the specific string-type and single-line errors and the unchanged revision.
- All 158 active core tests, 80 headless canvas tests and scoped Clippy passed. Rebuilt CT and ran `tools/verify-canvas.ps1` with a synthetic profile. Verified both address errors, 11 readable drawings and one separately reported broken head.

### Respect dialog focus and preserve address input

- Reproduced Tab then Enter failing to activate Cancel on an unchanged reference. Enter now submits only when the field owned focus at the start of the frame. The text dialog also checks Shift on the key event, preventing early submission when Shift was released in the same frame.
- egui single-line paste rewrites CR and LF to spaces. Keep the original pasted text in a wrapping field, show why it is invalid and allow correction. Shared domain logic trims only horizontal space in the editor, preserves quoted internal spacing, and keeps the strict CLI contract.
- Replayed the two failures plus unfocused Enter, invalid multiline paste, Unicode padding, long addresses, cancel, save and undo. All 82 headless canvas tests, 158 active core tests and scoped Clippy passed.

### Finish typed image placement

- The direct placement method now takes the same validated `CanvasImageWidth` as the UI and CLI placement helpers. Updated fixture, integration and benchmark callers. No placement call accepts a raw optional width.
- All 158 core and 82 editor tests passed, along with scoped Clippy and both opt-in cache-pressure tests. Six distinct sources across split views peaked at 123.078 MiB in the texture cache with at most 8 MiB submitted per frame and no neighboring eviction. Returning to an existing view produced zero idle reads.

### Reshape existing paths without disconnecting them

- Checked Excalidraw `82d5847e5` in `packages/element/src/linearElementEditor.ts`, the related tests, `packages/common/src/constants.ts` and `actionDeleteSelected.tsx`. A 10-point drag adds a bend on a selected line or arrow. Suppress handles on segments shorter than 40 screen points. Calculate half distance along the actual curve, shared with label geometry. The UI and CLI use `insert_point`, `set_point` and `remove_point`.
- Clicking an interior vertex selects it. Arrow keys nudge it and Delete removes just that bend. Esc cancels the drag or clears point selection. Off-center clicks leave endpoints in place. A document change clears transient point selection. Never add or remove bends on locked, rotated, auto-routed or freehand records. Fixed routes reject individual point changes as well.
- Headless replay caught egui taking focus after an arrow nudge and before Esc reached the drawing. Lock those keys to the focused drawing while leaving Tab free. A three-size window review exposed a handle covering a letter. Reveal that handle as an outline only on hover or selection. Increase shared curve sampling for smoother high-density output.
- Scoped Clippy and all 161 active core and 85 active canvas interaction, layout and cache tests passed. The CLI smoke verified insertion and removal on a bound arrow without replacing its label. The editor test matched preview to release, exercised undo and redo, and checked the handle paint over text. Confirmed the updated `tools/review-canvas.ps1 -Bends` in CT at 1420 × 860, 980 × 650 and 760 × 550.

### Measure 256 distinct 4K screenshots

- The opt-in `canvas_benchmark::large_4k_contact_sheet` test expands the grid to 16 × 16. Jump targets now follow the grid size. Measure portable import separately from preview generation and managed scene reopen. The transfer script declares its PowerShell 7.3 minimum for the .NET stream APIs it uses.
- One Windows debug run on synthetic 3840 × 2160 screenshots with headless egui at 1536 × 864 logical points. Warm fitted CPU frame p95 at 1× display scale measured 0.089, 0.202, 0.365 and 1.175 ms for 1, 16, 64 and 256 images. With 256 images at 2.112% zoom, all previews appeared in 59 ms at 1× and 98 ms at 2×, using 9 and 36 MiB of textures. No original decodes in either case. The 116-frame zoom sweep made no texture submissions or reads and had zero missing frames. At the junction of four originals at 100% zoom, previews appeared in 47 ms, full detail in 1030 ms, with 104.201 MiB resident and at most 7.998 MiB submitted per frame.
- The 256 images comprise 8100 MiB of raw pixels, 226.89 MiB of PNGs and 266 MiB of previews. Import of the 302.69 MiB portable file took 4.21 s. After import, first display took 528 ms and generating all previews from originals took 19.61 s. A managed reopen took 54 ms plus 55 ms to show all previews in a new context. The first portable view remains the expensive case.
- The separate `./tools/measure-canvas-transfer.ps1 -PasteBurst -Counts 1,16,64,256` test passed in fresh processes. At 256 pastes, first display took 57 ms and all saves completed in 85.58 s. Process peak working set was 175.61 MiB. Of 4895 measured frames, CPU p95 was 3.093 ms and p99 was 4.855 ms. One frame exceeded 16.67 ms (34.312 ms). CPU frame measurements include tessellation and exclude OS clipboard capture and GPU presentation. Timings vary between runs. Both fitted benchmark sizes and scoped Clippy passed.

### Keep curves visible between offscreen vertices

- A 40 × 24 viewport crossing only the bowed middle of a rounded path rendered white at its center. The path itself hit the test point. Visibility used just the vertices, so the stroke was skipped before painting.
- Bound each Catmull–Rom span using the control polygons of two cubic Bézier halves. This requires no allocation or offscreen tessellation. Rotate the resulting bounds around the same source pivot used to draw the path. The fitted export, PNG and SVG center pixel, ordinary picks and rotated picks now agree.
- Ran focused Clippy and all 162 active core tests. The new regression failed on white instead of purple before the change, then passed with both renderers.

### Keep drags attached to their original selection

- Neon’s review through `c720befb` flagged selection changes during drags. Before the fix, replaying Ctrl+A and Delete during a move removed both shapes. Switching between lines during a midpoint drag wrote a new vertex into the other line on release.
- Ignore editing shortcuts while a drawing gesture is active, except Esc. Cancel the edit on a change of selection, document or recovery head. A pan can continue while images arrive. Track an active bend by element ID and point index, and validate it before nudging, removing or showing the point. Returning to the start of a midpoint drag cancels the insertion. A ring shows the active handle over a label without obscuring it.
- Both new headless tests failed before the fix. Afterward all 87 active canvas UI tests and scoped Clippy passed, including move and resize previews, switching lines during both kinds of point edit, cancellation, and handle visibility. The two existing dependency warnings concern unrelated UI modules. Confirmed that card lines below two screen points are skipped before font sizing and that the resource reference reader validates the address against the visible text.

### Distinguish empty constraints and draw local elbow corners

- Checked `packages/excalidraw/data/restore.ts`, `packages/element/src/{newElement,types,shape}.ts` and the upstream `elbowArrow.test.tsx` fixture at `82d5847e5`. New ordinary arrows usually omit fixed segments. An explicitly empty list contains no indices to protect. Preserve it verbatim on ordinary paths, even when padded. Elbow arrows and other nonempty or unrecognized constraints still prevent individual edits.
- Draw local quadratic corners on Excalidraw elbows. Trim by at most 16 world units and at most half of either adjacent leg. Keep degenerate and nonorthogonal vertices intact. The same geometry supplies hit testing, labels and static rendering.
- Reproduced both failures before the change. The upstream five-point path now passes the tangent and midpoint checks. An insert, move and removal on an ordinary arrow retain the original empty field. All 164 active core tests and scoped Clippy passed.

### Keep a return arrow on its box

- Verified `updateBoundArrow` in Excalidraw’s `binding.ts` and `LinearElementEditor.movePoints`. If both ends target the same element, interior points follow the first endpoint. Between distinct owners, moving just one box still leaves the intermediate bends in world space.
- The old loop grew from 104 to 152 units high during a simple translation. The fixed loop and its label translate together. Resizing the box also keeps the two endpoints anchored independently. Replayed a five-click curved arrow, drag preview, release and undo through egui.
- Scoped Clippy, 165 active core tests and 88 active canvas UI tests passed.

### Keep lossless clipboard colors and reduce PNG work

- Large generated screenshots can use a byte index for every pixel if all the RGBA colors fit in the 256 slots of a PNG palette. A sparse probe lets photographs fall back early. A full pass checks every pixel, including hidden color under alpha zero. The 257th distinct color triggers lossless RGBA even if it is the last pixel. Actual dropped or imported source files keep their exact bytes.
- Reuse the PNG decoder for validation, decompression and unfiltering. Expand static, noninterlaced, eight-bit indices directly into their final rows. Check the standard image buffer limit before allocating. Only reserve one RGBA buffer on an extra preview worker if the prefix confirms this path. The strip exporter shares the same row expansion. Other encodings continue to use the general path.
- The opt-in `palette_costs` test compares synthetic text, dashboard, gradient, transparency and dithering at 3840 × 2160. The first prototype doubled palette decode time on a dashboard. Direct row expansion brought that down to 99 ms, versus 182 ms for the RGBA baseline. A full map lookup on every color transition also regressed dithering to 1704 ms per encode. A small cache with exact color comparisons brought it to 540 ms versus 1072 ms in RGBA. The high-color gradient took 1052 ms in both modes. Rechecked every pixel and cross-checked all 256 palette entries with the standard decoder.
- On the same Windows debug 256-image grid as before, original PNG data fell from 226.89 to 70.06 MiB, the portable document from 302.69 to 93.57 MiB and median individual save time from 699 to 358 ms. The derived previews still take 266 MiB. Import took 1.73 s. The first visible image appeared 460 ms later and the cold view filled in 14.57 s. A managed reopen took 51 ms plus 41 ms for all previews, without original decodes. At 1× and 2× display scales warm fitted p95 was 1.184 and 1.183 ms. The 116-frame zoom sweep had no missing frames, reads or uploads.
- Scoped Clippy, 168 active core tests, 88 active canvas UI tests and the two cache pressure cases passed. The six-image test peaked at 123.078 MiB in textures and at most 8 MiB submitted per frame, with no eviction of neighboring views.
- In fresh synthetic paste processes, all 256 images saved in 44.71 s versus 85.58 s. First display was 59 ms versus 57 ms. The extra byte-per-pixel work buffer and faster flow of completed images carry a cost. Process peak working set rose from 175.61 to 187.79 MiB, frame p95 from 3.093 to 4.261 ms, and p99 from 4.855 to 6.021 ms. One of 2393 frames exceeded 16.67 ms. This measures headless CPU time including tessellation, excluding clipboard capture and GPU presentation. These particular dashboard fixtures have few colors. Photographs and complex screenshots still use RGBA.

### Verify the full 4K grid through CT's desktop and CLI

- Run `tools/review-canvas.ps1 -ImageBenchmark -Include256 -Sizes 1640x900,980x650` for one isolated profile with 1, 16, 64 and 256 synthetic 4K dashboards. The 256 originals represent 8,100 MiB of RGBA. The script took 16 screenshots through the real no-account CT window, checked both saved detail views on return to Overview at each size and closed each window. I inspected the full 16 × 16 drawing at 0.8% in the compact capture, the 100% junction in the wide capture and its matching thumbnail in each layout.
- The repeated debug CPU run at 1536 × 864 had warm fitted p95 of 0.102, 0.174, 0.529 and 2.343 ms at 1×. At 256, measured p95 varied from 1.184 ms in the preceding run to 2.343 ms here. The warm 116-frame sweep took 2.178 ms at p95 with zero reads, new uploads or missing frames. The fitted drawing used 9 MiB of textures at 1× and 36 MiB at 2×. A fresh portable import took 2.37 s, then 444 ms for the first image and 14.72 s for all 256. The managed reopen took 83 ms plus 67 ms for all previews. GPU time and real clipboard access are excluded.
- The separate real CLI process run verified byte-identical editable round trips for all four documents, new IDs and unchanged image bytes for copy and paste into empty libraries, durable undo and redo, and discovery of all four files with 337 elements. For the 256-image file, the CLI exported 98,116,556 bytes in 904 ms, imported in 1,939 ms and pasted the entire portable selection in 2,529 ms. The managed scene occupied 196,924 bytes, excluding shared originals and derived levels. `tools/verify-canvas.ps1` passed on a fresh profile.
- In a separate `-StaticExports` run, both outputs measured 62,916 × 36,036 pixels at the largest size. The SVG finished in 1.071 s at 62.02 MiB peak working set and preserved all 256 full-resolution embedded PNGs in stacking order. The flattened PNG took 200.36 s and peaked at 140.34 MiB, with 242,720,742 bytes on disk. Full uncompressed pixels would occupy 8.45 GiB. The script checks dimensions and file hashes without creating that bitmap. At 1, 16 and 64, the flattened PNGs matched the earlier true-color exports byte-for-byte. No earlier 256-image flattened file was available for comparison.

### Keep imported elbow constraints intact

- Reproduced the moving-target problem with the real local segment from upstream `packages/element/tests/elbowArrow.test.tsx` on a synthetic connected drawing. Before the fix a group movement left the bends behind, shortening the route bounds from 34.15 to 20 without updating the fixed segment.
- Move an unselected fixed or rotated arrow rigidly when both bound targets move together. Preview and commit agree. An individual target movement or resize that would require a new route is refused with guidance. Moving the arrow explicitly still detaches unselected targets. CT does not implement Excalidraw's automatic elbow router.
- Verified Neon's observation about the strict dot product against `packages/element/src/shape.ts` and its tests at 82d5847e5. Smooth tiny numerical drift, suppress an isolated subpixel jog between two longer legs in the same direction, and eliminate duplicate sample positions. Short U-turns and runs of short corners stay visible. None of these paint changes edit the imported points.
- The movement and jog tests both failed before the change and passed afterward. The tool-switch concern in the same review does not reproduce. The existing switch guard returns before changing tools when a gesture is active.

### Distinguish PNG probe limits from damaged palette data

- Verified Neon's PNG findings with a valid 32 KiB text chunk that exceeds the preview prefix, a damaged palette and two generated alpha cases. The fast path previously returned the same result for the short probe and a bad palette CRC. The regular worker already reported the corruption, so it was a delayed diagnostic. The prefix decoder uses a memory cursor and the underlying buffered file read already propagates I/O errors.
- Retry on a regular worker for a short prefix only if the file has more data. Surface palette errors immediately. Both decoders now use the same image allocation limits. Read the first pixel fallibly, omit a redundant transparency chunk for opaque images and write only up to the last nonopaque alpha. The two regressions failed before the change and now pass, including checks on decoded pixels and the PNG header.
- Verification across this change and the elbow fix passed with 172 active core tests, 88 active editor and navigation tests and scoped Clippy over four packages. The same two pre-existing Cargo metadata warnings remain for the UI dependencies on HCL and zombies.

### Edit individual arrowheads and relationship markers

- Checked upstream Excalidraw `82d5847e5` in `packages/element/src/{types,arrowheads,bounds,shape}.ts`. The editor, marker samples, hit testing, selection bounds, PNG and SVG use the same terminal geometry. Curved tips follow the drawn tangent. Sizes and outlines approximate the native symbols without reproducing the hand-drawn renderer.
- The Style menu and `ct excalidraw edit` set one end for the selected arrows. The `show` projection now exposes optional `start_arrowhead` and `end_arrowhead` values in place of the development booleans `start_arrow` and `end_arrow`. Fourteen named shapes and plain ends are available. Older dot and crowfoot spellings survive unrelated edits. Unknown names remain in the editable file with a display warning. JSON Canvas keeps the two ordinary states and requires loss consent to reduce other markers to arrows.
- Verified 175 core tests, 89 editor and navigation tests, and scoped Clippy across four packages. The menu test found a focus bug after picking a style. It now chooses **Open circle** in a 580 × 460 editor, checks both ends in the saved drawing, and uses Ctrl+Z to restore the original marker. The real CLI verification checks the endpoint data. `./tools/review-canvas.ps1 -Arrowheads` produces the account and order example and all marker samples at three window sizes, plus editable, PNG and SVG exports.

## Design notes and sources

- Existing `ExcalidrawScene` emits a deliberately narrow discovery diagram. Its sibling `ExcalidrawInteractiveDocument` preserves extension fields as JSON at the transport boundary. Reuse that boundary and keep typed editable geometry separate from binary storage. Avoid reparsing the scene during paint.
- [Excalidraw](https://github.com/excalidraw/excalidraw/tree/82d5847e5) was inspected locally at `82d5847e5` (MIT). See `packages/excalidraw/data/{json,image,encode}.ts`, `scene/export.ts` and `appState.ts`. The [document schema](https://docs.excalidraw.com/docs/codebase/json-schema) carries element change metadata and embedded files. It has no portable undo log. Use CT-owned history. Keep view state out of the source. PNG uses a MIME-keyed tEXt chunk and SVG uses versioned comment-delimited base64, including a legacy encoding. A file extension alone proves nothing.
- Shortcut sources are `components/Tools.tsx`, `components/App.tsx` and `actions/action{Finalize,History,Canvas}.tsx`. Selection V/1, rectangle R/2, diamond D/3, ellipse O/4, arrow A/5, line L/6, text T/8, hand H. Multiple clicks commit path points. Clicking the last point again or pressing Enter or Escape finishes a path. Command/Ctrl+Z undoes, Shift+Command/Ctrl+Z or Command/Ctrl+Y redoes. Shift+1 fits the drawing, Shift+2 and Shift+3 target selection.
- Other checkouts were identified as `excalidraw/cli` at `d1e716f` and the `AAFC-Cloud/excalidraw-vscode` fork at `06bb63c` with `excalidraw/excalidraw-vscode` upstream. Neither is a runtime dependency.
- Follow `AGENTS.md` and TeamyStyle. Keep input types, operations and results discoverable. Window navigation accepts managed identifiers. Imported addresses and file references are data and must never resolve or run on their own.
