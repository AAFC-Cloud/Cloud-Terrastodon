# Canvas performance and visual checks

Use these fixtures from the repository root with PowerShell 7.3 or later. They work on local synthetic drawings. Captures and transfers keep their temporary profiles so you can compare results. Check disk space before a large run. For the editor itself, see the [canvas guide](native-canvas.md).

## Check a native window

```powershell
cargo build --locked --offline --bin cloud_terrastodon
./tools/verify-canvas.ps1
./tools/review-canvas.ps1 -Flow -Sizes 1420x860,980x650,760x550
./tools/review-canvas.ps1 -Crop -Sizes 1420x860,980x650,760x550
./tools/review-canvas.ps1 -Styles -Sizes 1420x860,980x650,760x550
```

The [CLI checks](../tools/verify-canvas.ps1) create a fresh profile and verify edits, discovery, history and file exchange. The window commands use the debug executable produced by the build above. Each capture targets only the process the script started, with authentication disabled.

For an isolated layout review, build the debug executable and run [review-canvas.ps1](../tools/review-canvas.ps1). It creates synthetic drawings and uses the normal `ct agent window capture` path. The explicit `egui --background-size 1280x800` option opens offscreen without activating the window. The size is in logical points. Screenshots include the display scale. Use `./tools/review-canvas.ps1 -JsonCanvas -Sizes 1420x860,980x650` to compare the official sample with an edited copy in both layouts. The script also writes each drawing as SVG, PNG and JSON Canvas. Use `-Bends` to inspect a selected curved connector and its handles. Use `-Groups` to review aligned cards made from shapes, labels and registry icons, then see Find highlight the source label. Use `-Flow` to create a two-tier ticket flowchart from the branch action, verify that Zen expands and restores the drawing area and compare the editable PNG and SVG with the original Excalidraw export.

Use `-Styles` to check a publishing diagram with curved, dotted and dashed connectors. It verifies an editable PNG and SVG by importing each and comparing the recovered Excalidraw bytes with the original scene.

Use `-Crop` to render a synthetic 3840 × 2160 build dashboard, keep a 3024 × 1614 region and compare the selected image with its editable crop frame at each window size, including in Zen mode. The script verifies the source dimensions and checks that opening crop mode does not advance history.

## Read the measurements

These are individual Windows development runs. A frame measures the headless egui pass including tessellation. It excludes operating system clipboard reads, GPU presentation and the display refresh. Paste times include lossless encoding and saving. Import, first display and reopen are separate operations. Timings depend on the build, hardware, image content and background load.

| Synthetic case | Observed result |
| --- | --- |
| 1,024 distinct full-color 4K images at 1.055% fit, 1× | Four meshes and 9.80 MiB of textures. First preview in 23–24 ms. Shared pages filled in 91.42 and 89.06 ms, individual textures in 87.03 and 88.52 ms. Warm frame p95 was 2.749 and 2.637 ms with sharing, 4.455 and 4.436 ms without |
| Same fit at 2× | 16 meshes and 37.58 MiB of textures. Shared pages filled in 128–149 ms, individual textures in 127–130 ms. Warm frame p95 was 2.470 and 2.685 ms with sharing, 4.102 and 4.410 ms without |
| Same grid at 100%, four images meeting in the viewport | With sharing, first preview in 31–47 ms, full detail in 623–691 ms, 104.2 MiB of textures |
| 3,014 MiB portable file with 1,024 full-color 4K screenshots | Import took 36.12 s. The first preview appeared 153 ms later and the last after 12.41 s. Reopen took 298 ms plus 166 ms for all previews with no original decodes |
| Two full-color paste bursts of 1,024 images at 3.125% | First image in 45 and 57 ms, all visible after 29.45 and 28.15 s. Final saves at 30.68 and 28.25 s. Warm and startup frames together gave p95 of 9.093 and 9.551 ms. CT submitted 7.50 MiB in each run |
| One 4K asset repeated 1,024 times in a selected group | Across four runs, warm drag p95 ranged from 3.66 to 4.27 ms. Median release was 12.99–14.69 ms and median time through save was 59.16–69.84 ms. The slowest individual release took 28.71 ms |

The large import and reopen ran separately from the paired texture tests. System load was 59% before the five sizes and 99% afterwards. The 1× fitted view took 6.36 ms at p95 in this run. It used 9.80 MiB of textures. The 1,024 full-color originals occupied 2,260 MiB and the on-disk previews another 1,059 MiB.

The paired view measurements used one executable and 20 fresh processes. System load was 13% at both ends. Sharing reduced warm frame times in both runs. The initial grid could take longer to fill. All 1,392 rapid zoom frames across 12 sequences reused resident previews, with no missing previews and no new reads, decodes or uploads. The paste tests ran separately. They measure a stream of arriving images while saving in the background.

A further four-process check on `0126b220` reproduced 1,024 fitted images in four shared meshes at 1×. Warm p95 was 2.62–2.99 ms. The individual textures took 4.05–4.17 ms. One individual run needed 763 ms for all previews. The other needed 90 ms. Shared pages took 89–103 ms. The 464 rapid zoom frames added no reads, decodes, uploads or missing previews. Keep the first-load variability in mind when comparing two machines.

The table’s paste runs used sharing throughout. On an earlier build, two 1,024-image paste runs per mode gave frame p95 of 11.18 and 11.48 ms for individual textures, and 9.37 and 9.22 ms for shared pages. Compare each mode within that build.

The [verification record](plans/native-canvas-verification.md) records the run conditions and earlier results, including slower outliers. The drag case isolates geometry costs. A release can still miss a 60 Hz frame even when the live drag is smooth.

The editor shares image levels between visible panes. It submits at most 8 MiB of canvas pixels per egui frame, including repeated layout passes. Large levels upload a few rows at a time with overlapping source pixels for smooth filtering. A complete preview stays visible while finer pixels arrive. If a replacement needs more space, CT first releases idle thumbnail pages. If two levels still cannot fit together, CT temporarily uses a smaller cached preview. Other visible images stay resident. The 128 MiB texture budget keeps 120 MiB for complete images and reserves 8 MiB for replacements, even as you switch tabs. Provisional paste previews use up to 8 MiB separately while originals are being saved. Their resolution follows the latest zoom when a worker starts sampling. The paste position and size come from the view at the time of the gesture. Worker memory, driver allocations, source files and the disposable on-disk previews are separate from that budget.

Neighboring images up to 128 pixels on their longest side can share texture pages. These pages can occupy up to 48 MiB of the working set. The editor prepares them in drawing order, uploads ready images together and updates only new slots on later frames. A pasted grid can use more meshes than the same scene reopened all at once. The page dimensions include borders when checking the device limit. During a paste burst, CT reserves rows for queued neighbors only when starting a page and only while they fit both the page pool and the working set. The shared pages use some extra space for borders and spare slots.

## Measure an interactive crop

```powershell
cargo test --quiet --locked --offline -p cloud_terrastodon_ui_egui --lib -- canvas::canvas_interaction_tests::cropping::measure_4k_crop --ignored --exact --nocapture --test-threads=1
```

This test creates a full-color 3840 × 2160 image, crops the center to 480 × 240 and waits for the correct level at each zoom. It then drags the right handle for 240 frames, checks the live width and cancels the edit. Each frame includes the cropped image, the faded original around it, the overlay, input and tessellation. After warmup the test fails on any new request, source decode, texture upload or content revision.

| Zoom | Active image level | Total resident textures | Median CPU frame | 95th percentile | Slowest frame |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 12.5% | 512 × 288 | 0.56 MiB | 0.78 ms | 0.98 ms | 1.58 ms |
| 25% | 1024 × 576 | 2.81 MiB | 0.79 ms | 0.87 ms | 1.22 ms |
| 100% | 3840 × 2160 | 33.98 MiB | 0.80 ms | 0.89 ms | 1.18 ms |
| 200% | 3840 × 2160 | 33.98 MiB | 0.79 ms | 0.89 ms | 1.18 ms |

Those values are one Windows debug run at 1360 × 840 logical points. Resident memory includes previously used levels kept for reuse. The measurement excludes the initial image load and the final disk save.

## Measure zoom, pan and reload

To measure and inspect the exact same synthetic images, run `./tools/review-canvas.ps1 -ImageBenchmark -Sizes 1640x900` after a debug build. This runs the ignored 4K benchmark, keeps its three drawings in a fresh temporary profile, captures each fitted to the actual editor viewport and takes a 100% detail view crossing an upload boundary and a 100% view of four neighboring screenshots. The final Overview capture shows those two details next to the 16-image drawing at its fitted zoom. The script checks the saved centers, sizes and zoom levels again after returning to Overview. The terminal prints the profile location, cold and warm timings, original decodes, bytes submitted and resident textures. Timing is CPU time in headless egui including tessellation. GPU presentation and OS clipboard latency are outside this test.

The same benchmark opens a portable copy in an empty library. Its first view decodes visible original images and builds reusable previews. The `portable-reopen` case uses a fresh egui context to show the effect of those previews. CT normally uses three image readers. On computers with more CPU cores, up to five additional readers can load small previews. Each extra reader checks the original PNG dimensions and encoded size against a 40 MiB source buffer allowance. Larger images and other formats still load through the regular readers.

For a longer 16 × 16 grid run, use the ignored test below. It prepares 256 different 3840 × 2160 screenshots, measures multiple zoom levels and display scales, and checks a cold portable import followed by a managed reopen. It only generates synthetic data. The default test uses an isolated temporary directory. Add `-Include256` to `./tools/review-canvas.ps1 -ImageBenchmark` to capture all four sizes in the real editor, including the fitted 256-image drawing and the 100% junction. The transfer script recognizes this set of fixtures. With `-StaticExports` it also verifies the original bytes of each image embedded in the SVG. Full-resolution PNG exports can take several minutes on the largest grid.

```powershell
cargo test --locked --offline -p cloud_terrastodon_ui_egui --lib -- canvas_benchmark::large_4k_contact_sheet --ignored --nocapture --test-threads=1
```

To test a 32 × 32 grid, use the command below. It measures 1, 16, 64, 256 and 1,024 distinct screenshots. Each size includes a portable import into a second library and a managed reopen. Allow several minutes and at least 5 GiB of temporary space for limited colors. For full color, replace `thousand_4k_screenshots` with `thousand_full_color_4k_screenshots` and allow at least 12 GiB.

For the offscreen CLI review, run `./tools/review-canvas.ps1 -ImageBenchmark -Include1024 -FullColor -Sizes 1640x900,980x650`. This keeps the five synthetic drawings with their shared originals and previews. The optional transfer script recognizes all five drawings. It keeps several additional copies of the portable files and images in a separate directory, so check available space before starting it.

```powershell
cargo test --locked --offline -p cloud_terrastodon_ui_egui --lib -- canvas_benchmark::thousand_4k_screenshots --ignored --nocapture --test-threads=1
```

### Replay saved grids

Use `-ReplayViews` with the review directory printed by the image benchmark to measure the same drawings again. It checks for the synthetic titles, revisions and image counts before reopening a grid. It leaves the saved view and history in place. This avoids regenerating or importing the portable files. Adjust `-Counts` to the drawing sizes available in that directory.

```powershell
./tools/measure-canvas-transfer.ps1 -ReplayViews -ReviewRoot $review -Counts 1,16,64,256,1024
./tools/measure-canvas-transfer.ps1 -ReplayViews -ReviewRoot $review -Counts 64,1024 -CompareThumbnails
```

Each trial runs in a fresh process with a separate texture cache for each view. The 1536 × 864 surface starts at 100% and 25%, then fits the drawing at one and two pixels per point. The compact view matches the editor area in a 980 × 650 review window at two pixels per point. Counts of 64 and above include a 100% view where four images meet and a separate zoom sweep. The sweep prints missing frames, reads, decodes and uploads in the terminal and writes them to `transitions.csv`. Use `Trial` to match each row there to its six views in `measurements.csv`. The two repeats of each texture mode have distinct trial numbers. Compare mode uses the same four-trial order as the paste test.

Each row in `measurements.csv` describes one view. The process memory and elapsed time on those rows cover the whole trial. Use `ready_ms` for a cold texture cache, `warm_p95_ms` for the 95th percentile of 180 panning frames, `meshes` for the most image meshes in a warm frame, `packed` for visible sources sharing a page, and `max_side` for the longest side of any resident primary in pixels. The OS file cache can stay warm between processes.

To check allocation for mixed native sizes and more than one open drawing, run these small fixtures. The first uses 256 equal-width placements with a single 64 × 36 image among 32 × 32 icons, then swaps their proportions. The second shows 128 thumbnails beside 16 previously loaded ones. Each test checks the allocated bytes and image mesh count after the views settle.

```powershell
cargo test --locked --offline -p cloud_terrastodon_ui_egui --lib -- a_single_different_native_size two_overview_panes --nocapture --test-threads=1
```

To check switching drawings and pasting beside retained detail, run the pressure cases separately. The two-grid test keeps 29 native textures at 116 MiB, zooms out and admits 80 new thumbnails. It compares the cache to egui’s allocation records on each pass and checks that the arrivals share two textures. It then leaves both grids, adds two new images and verifies that all 29 sharper images stay resident without a reload. The other cases pin a single tile on a partially visible page, switch between full-size and filtered images in split views and sharpen a 4K square beside idle thumbnails. For that upgrade, a 103.312 MiB set of visible textures fits beside 10.315 MiB of idle pages. Retaining the previous 16.031 MiB level during upload would exceed 128 MiB. Releasing idle pages lets CT sharpen the image in one request instead of two.

```powershell
cargo test --locked --offline -p cloud_terrastodon_ui_egui --lib -- provisional_square_estimates a_partial_thumbnail_pool retained_detail_and_simultaneous_pastes --test-threads=1
cargo test --locked --offline -p cloud_terrastodon_ui_egui --lib -- canvas_benchmark::pressure --ignored --nocapture --test-threads=1
```

## Measure portable transfers

To measure the real CLI with those fixtures, use PowerShell 7.3 or later to run `./tools/measure-canvas-transfer.ps1 -ReviewRoot <review-directory>`. Supply the directory containing the review's `profile` folder. It reports wall time, CPU time and sampled process memory for each command. It also verifies the original image files, a copy and paste between temporary libraries, undo and redo. The printed transfer directory contains the exports and `measurements.csv`.

For a shorter run, add `-Counts 1,16,64` to the file command. This also works with `-StaticExports`. By default the file tests include every size in the fixture. Each requested size is exported once, in increasing order. The review directory must contain each requested drawing.

The development profile optimizes the workspace's base64 0.22 codec. Before and after that change, the CLI processed the same synthetic files with the following wall times. Each figure includes one Windows process launch. Sizes are for the portable scene. The paste command reads a separate selection file produced by `copy-elements`.

| Full-color 4K images | Portable bytes | Operation | Earlier build | Optimized codec |
| --- | ---: | --- | ---: | ---: |
| 16 | 49,375,209 | Import | 998 and 1,140 ms | 575 and 545 ms |
| 16 | 49,375,209 | Paste elements from a file | 959 and 1,155 ms | 622 and 568 ms |
| 64 | 197,541,943 | Import | 2,967 ms | 1,445 ms |
| 64 | 197,541,943 | Paste elements from a file | 3,125 ms | 1,433 ms |
| 64 | 197,541,943 | Export | 1,633 ms | 911 ms |

These are individual runs. The machine started the larger runs at different loads. The 64-image import also used less process CPU time, down from 2,750 to 1,203 ms. The sampled peak working sets were 72.8 and 72.7 MiB. The exported files matched byte for byte. Reopening a managed document skips the embedded base64. The second inspection of that drawing took 245 and 248 ms.

For a separate full-resolution PNG and SVG run, add `-StaticExports`. The script checks dimensions and writes sizes and SHA-256 hashes to `exports.csv`. Compare those receipts across builds using the same review directory. Full-size exports can take a minute or longer on a debug build.

## Measure concurrent pastes

Use `./tools/measure-canvas-transfer.ps1 -PasteBurst` to time concurrent pastes and saves. Supply `-Counts 1,16,16,16,64` to include repeat runs. Each count runs the headless desktop test in a fresh process with distinct synthetic 4K images. Open `measurements.csv` during a run to see each completed trial. It records the first visible image, halfway and final save times, frame percentiles and memory.

For a larger run, use `./tools/measure-canvas-transfer.ps1 -PasteBurst -FullColor -Counts 1,16,64,256,1024`. Allow several GiB of free temporary space for the largest case. The test pans while the queue drains and keeps the entire sheet in view. A disappearing tile fails the run. After timing, it reopens the scene, checks placement order and the original pixels of the first, middle and last screenshots, counts revisions, then undoes and redoes the last paste.

To compare thumbnail batching in one build, use `./tools/measure-canvas-transfer.ps1 -PasteBurst -FullColor -Counts 1024 -CompareThumbnails`. Each count runs four times. The first and last runs give the shared pool zero bytes. Both middle runs use the standard budget. Every run keeps the same upload and overall texture limits. Compare the two pairs and check for background load before attributing a change to rendering. Remove `-FullColor` for the indexed palette.

| Column | What it measures |
| --- | --- |
| `first_visible_ms`, `half_visible_s`, `all_visible_s` | Time from the start of enqueueing to the first, halfway and complete set of image tiles in egui’s tessellated output |
| `previewed` | How many images first appeared before the editor received their committed revision |
| `shared` | 1 allows the standard thumbnail pool, 0 forces individual textures. Device limits and larger images can still require individual textures when sharing is enabled |
| `peak_meshes`, `final_meshes` | Largest and final counts of image meshes sent to the renderer in a frame |
| `peak_allocated_mib` | Peak bytes reported by egui for canvas textures across frames, including provisional previews, in MiB |
| `source_decodes`, `requests`, `uploads` | Full-resolution decodes, background requests and published image levels during the run. Upload bytes also include provisional previews |

The frame CPU timer excludes the mesh inspection. Process wall time includes the checks after the last paint. Frame numbers start at one. The `slowest_*` columns describe the slowest frame of the entire run. The `later_*` columns report the slowest frame after the first, even if startup took longer. A zero `later_frame` means there was only one frame. Each group reports the egui pass before tessellation, committed images, submitted texture bytes and timings for polling, painting, texture preparation and tessellation. The editor draws first, then the texture queue runs. Total frame time also includes egui overhead. Nearest-rank percentiles include startup. Clipboard capture and GPU presentation are excluded.

For full-color images, add `-FullColor` to `./tools/review-canvas.ps1 -ImageBenchmark` or `./tools/measure-canvas-transfer.ps1 -PasteBurst`. Each dashboard includes four dithered heat maps. The view benchmark reports how many source PNGs are indexed and how many are full color. It checks the image hashes on a portable round trip and compares a decoded image with the original pixels at each count. With `-Include256` the review keeps all four drawings. Use `-Counts 1,16,64,256` to measure the matching paste bursts.

## Isolate encoding, revision and edit costs

Development builds optimize the canvas library, PNG 0.18, fdeflate, simd-adler32 and crc32fast. This adds compilation work on the first build and on changes to the library. The release profile is unchanged. To isolate encoding and decoding from frame times, run `cargo test --locked --offline -p cloud_terrastodon_excalidraw --lib -- canvas_raster::tests::palette_costs --ignored --nocapture --test-threads=1`. It checks the decoded pixels against five synthetic originals. To compare the previous development settings, insert `--config 'profile.dev.package.simd-adler32.opt-level=0' --config 'profile.dev.package.crc32fast.opt-level=0'` before the `--` test separator. These settings affect the build of other crates that use those PNG dependencies as well.

To isolate the cost of saving a revision from image processing, use the command below. It builds up to 1,024 distinct one-pixel sources. Each of nine edits per size adds a new image to the same starting document. The test compares every saved scene with direct Facet output and reopens it. Times are in milliseconds. The scene file includes the asset references. The separate revision and head writes are outside this measurement.

```powershell
cargo test --offline --locked --quiet -p cloud_terrastodon_excalidraw --lib -- canvas::canvas_store::tests::measure_managed_image_revisions --ignored --exact --nocapture --test-threads=1
```

Measure the edit itself with `cargo test --quiet --offline --locked -p cloud_terrastodon_excalidraw --lib -- canvas::canvas_store::tests::measure_drawing_edits --ignored --exact --nocapture --test-threads=1`. At each image count, the fixture applies nine fresh instances of each edit and times the content comparison separately. It checks every result by rebuilding the drawing from the in-memory scene. The **mixed** case moves a node from the official JSON Canvas sample among the images. The **last** case moves a box above the images. The **batch** case groups the sheet, adds a separate box, labels it and moves it, all as one undo step. These measurements exclude disk writes, image decoding, paint and GPU presentation.

Use `cargo test --quiet --locked --offline -p cloud_terrastodon_ui_egui --lib -- dragging_selected_4k_copies --ignored --nocapture --test-threads=1` to measure a selected group in the fitted 1024 × 760 editor. This test reuses one 4K asset at 16, 64, 256 and 1,024 placements to isolate selection and geometry work. At each size, it samples 100 warm frames and cancels that drag. Nine more drags commit. The release time includes egui tessellation. The through-save time includes the release and waiting for persistence. The test also reopens the drawing and checks undo and redo.
