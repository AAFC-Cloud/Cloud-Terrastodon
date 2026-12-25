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

## Design notes and sources

- Existing `ExcalidrawScene` emits a deliberately narrow discovery diagram. Its sibling `ExcalidrawInteractiveDocument` preserves extension fields as JSON at the transport boundary. Reuse that boundary and keep typed editable geometry separate from binary storage. Avoid reparsing the scene during paint.
- [Excalidraw](https://github.com/excalidraw/excalidraw/tree/82d5847e5) was inspected locally at `82d5847e5` (MIT). See `packages/excalidraw/data/{json,image,encode}.ts`, `scene/export.ts` and `appState.ts`. The [document schema](https://docs.excalidraw.com/docs/codebase/json-schema) carries element change metadata and embedded files. It has no portable undo log. Use CT-owned history. Keep view state out of the source. PNG uses a MIME-keyed tEXt chunk and SVG uses versioned comment-delimited base64, including a legacy encoding. A file extension alone proves nothing.
- Shortcut sources are `components/Tools.tsx`, `components/App.tsx` and `actions/action{Finalize,History,Canvas}.tsx`. Selection V/1, rectangle R/2, diamond D/3, ellipse O/4, arrow A/5, line L/6, text T/8, hand H. Multiple clicks commit path points. Clicking the last point again or pressing Enter or Escape finishes a path. Command/Ctrl+Z undoes, Shift+Command/Ctrl+Z or Command/Ctrl+Y redoes. Shift+1 fits the drawing, Shift+2 and Shift+3 target selection.
- Other checkouts were identified as `excalidraw/cli` at `d1e716f` and the `AAFC-Cloud/excalidraw-vscode` fork at `06bb63c` with `excalidraw/excalidraw-vscode` upstream. Neither is a runtime dependency.
- Follow `AGENTS.md` and TeamyStyle. Keep input types, operations and results discoverable. Window navigation accepts managed identifiers. Imported addresses and file references are data and must never resolve or run on their own.
