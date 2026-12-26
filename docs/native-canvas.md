# Native canvas editor

Use `ct excalidraw` for local drawings. The CLI and desktop editor share a managed library in the active CT profile. An import creates a new document with its own history. It never edits the selected file. An export needs a new destination. No cloud account is needed.

## Open the desktop editor

Select **Excalidraw** in the main navigation. **Overview** lists recently edited drawings. Each row shows the last zoom level and a preview of the area you left open. Hover over the thumbnail to enlarge that same view, including its empty space. Use **Folders** to configure discovery roots, then **Scan folders**. New drawings and imported copies open in **Editor**. If you navigate away before the operation finishes, CT opens the result in a background tab. When two panes show the same drawing, the selected pane sets the saved viewport. Both panes share the center and zoom. **Export** creates a separate file. **History** previews any saved revision without replacing the drawing. Choose **Saved viewport** to compare the same location across revisions. **Restore** adds another undoable edit.

Where you drop a file determines its use. Drop one drawing on **Overview** to import an editable copy. PNG or SVG imports require a valid embedded scene. Drop a folder on **Folders** to fill the path, then choose **Add folder** and **Scan folders** separately. Drop PNG, JPEG, GIF, WebP, BMP or ICO files on **Editor** to place them as images, including when a PNG happens to contain a drawing. Multiple images form a grid with a separate undo step per file. When CT cannot read one of those files, it reports each failure and continues with the remaining images. Each insertion uses the same placement and original-byte storage as `ct excalidraw image`.

The **CLI** address follows your view. Choose a past revision to copy its inspection command. Enter a matching destination on **Export** to copy a command with that exact revision and the selected options. The viewport is always the latest one saved for the drawing. Copying a command leaves it up to you when to run it.

If you edit the drawing from the CLI, CT checks for changes as you use the window. Use **Refresh** for an immediate reload of a saved drawing. Offscreen windows launched with `--background-size` also check for changes while waiting for commands. Your export path, History selection and undismissed messages stay in this CT session when a drawing reloads. Restarting CT resets those temporary choices. Your drawings, selection, history, viewports and discovery folders remain available.

The editor saves gestures automatically. Selection and view changes are saved separately from content edits. Undo and redo keep the current selection wherever its elements are still editable. Restoring an older revision starts with no selection. A concurrent edit from another window or the CLI can interrupt saving. If that happens, CT stops the queue and reports how many later actions were skipped. **Keep these changes in a new drawing** saves what you see, including an image, icon or cut that was ready to save when the conflict occurred. An unfinished label, text edit or multi-click path reopens on the recovered copy. Finish it to save a separate undoable edit. **Discard unsaved changes and reload** opens the newer version and drops any unfinished input. Repeat any skipped actions on your chosen copy. Normal window close waits for queued writes and flushes a recent pan or zoom immediately. If an unfinished path, changed text or save conflict needs attention, CT returns to the drawing. If a paste or export fails after you request close, CT shows the error before the window can close. If you cancel a save from CT’s background work list, a write already in progress finishes. Later actions stop. Keep a copy if CT offers recovery, then repeat any interrupted commands. A forced stop or crash can still lose in-flight work.

While images are being saved you can pan, zoom, fit the current drawing and paste more images or text. Other edits are unavailable until the operation finishes. Undo and redo ignore unfinished paths, drags and open dialogs. Finish a path before pasting. Switching tools commits a path with at least two points.

| Task | Controls |
| --- | --- |
| Find text | **Ctrl+F** or **More → Find in drawing**. Press Enter or Down for the next result, Shift+Enter or Up for the previous one. Press Escape to close Find |
| Search shortcuts | Press **?** or open **More → Keyboard shortcuts**. Search by action or key, including `?` or `Ctrl+-`. Press Escape or choose **Close** to return to your drawing |
| Rename a drawing | **More → Rename drawing**, type a new name and press Enter. Escape cancels |
| Select or move | V or 1, drag a selection box, Shift+click to add or remove, Alt+drag to copy |
| Group or ungroup | Ctrl+G or Ctrl+Shift+G, also available in **More**. Click a group to select it. Ctrl+click or double-click to choose one member. Ctrl+drag a box to select individual members |
| Align a selection | Ctrl+Shift+Left, Right, Up or Down aligns the corresponding edge. **More → Align & distribute** also offers horizontal and vertical centering |
| Space evenly | Alt+H for horizontal gaps or Alt+V for vertical gaps, also in **More → Align & distribute** |
| Draw a box, diamond or ellipse | R or 2, D or 3, O or 4. Hold Alt to draw from the center, Shift for equal sides, or both |
| Grow a flowchart | Select one box, ellipse or diamond. Hold Ctrl and press an arrow key. Repeat for siblings or change direction to start over. Release Ctrl to add them together, or press Esc to cancel. **More → Add branch** adds one child |
| Draw an arrow or line | A or 5, L or 6. Drag once or click a series of points. Press Enter, click the last point again or double-click to finish |
| Change an arrowhead | Select one or more arrows, then **Style → Start** or **Style → End**. Hover a sample for its name. Use **More → Style** if the footer is narrow |
| Connect shapes or images | Finish near a highlighted edge. Filled endpoint handles stay attached as the target moves. Hold Ctrl when finishing or dragging an endpoint to leave it free |
| Smooth an arrow | Press A again while Arrow is active, or choose Curve. Drag a selected path's vertex to edit it |
| Add a bend | Select a line or arrow and drag a pale midpoint handle. Return to the starting point or press Esc during the drag to cancel. Zoom in for handles on short segments. A handle behind a label appears when you hover |
| Move or remove a bend | Click an interior vertex. Nudge it with arrow keys, hold Shift for larger steps, press Delete or Backspace to remove the bend, or Esc to select the whole path again |
| Draw freehand or erase | P, X or 7 for freehand and E or 0 to erase |
| Write or edit text | T or 8, or double-click a blank spot. Enter saves, Shift+Enter inserts a line break and Esc cancels |
| Label a shape or arrow | Select it and press Enter, double-click it or click it with the Text tool. Clear an existing label and press Enter to remove it. Alt+click with Text adds separate text. **More** offers **Unbind label** and **Remove label** |
| Insert imagery | Drop raster images, paste with Ctrl+V, or use 9 for a path |
| Insert a registry icon | Alt+Q, type a few letters, use the arrow keys and Enter |
| Insert a CT reference | Drag a tab onto the drawing or use Link. The original tab stays open |
| Edit a CT reference | Select a card and press Enter or double-click it. Use Ctrl+A and Ctrl+C in the field to copy the complete address. Escape cancels |
| Keep drawing with the chosen tool | Q |
| Move or resize | Arrow keys nudge a selection. Shift increases the step to 10. Drag a corner to resize. Alt keeps the center fixed. Shift keeps the proportions of shapes and frees the proportions of images |
| Copy, cut or paste | Ctrl+C, Ctrl+X or Ctrl+V over the drawing. Pasted elements center on the pointer |
| Fade an element or a selection | **Style → Opacity** changes the selected elements and their attached labels in one step. The menu shows the shared percentage or **Mixed**. Use 100% to restore full opacity |
| Duplicate, select all or delete | Ctrl+D, Ctrl+A or Delete |
| Move backward or forward one layer | Ctrl+[ or Ctrl+] or **More → Layer**. Add Shift to send to the back or bring to the front. On macOS use Command and add Option for the back or front |
| Pan or zoom | Space+drag, middle drag, H or scroll to pan. Ctrl+scroll zooms at the pointer. Ctrl with + or − zooms in or out. Ctrl+0 resets zoom. These commands take priority if the same key also acts as a bracket on another keyboard layout |
| Frame content | Shift+1 for the drawing, Shift+2 for the selection or Shift+3 to allow zooming in on the selection |
| Undo or redo | Ctrl+Z, Ctrl+Shift+Z or Ctrl+Y |

Use the process ID from your own running CT window for scripted navigation. The following commands target the current tab. Omit `--current` to open a new tab.

```powershell
ct agent window navigate excalidraw --current --pid $windowId
ct agent window navigate excalidraw/folders --current --pid $windowId
ct agent window navigate "excalidraw/$id/editor" --current --pid $windowId
ct agent window navigate "excalidraw/$id/find/New request" --current --pid $windowId
ct agent window navigate "excalidraw/$id/export" --current --pid $windowId
ct agent window navigate "excalidraw/$id/history" --current --pid $windowId
```

For an isolated layout review, build the debug executable and run [review-canvas.ps1](../tools/review-canvas.ps1). It creates synthetic drawings and uses the normal `ct agent window capture` path. The explicit `egui --background-size 1280x800` option opens offscreen without activating the window. The size is in logical points. Screenshots include the display scale. Use `./tools/review-canvas.ps1 -JsonCanvas -Sizes 1420x860,980x650` to compare the official sample with an edited copy in both layouts. The script also writes each drawing as SVG, PNG and JSON Canvas. Use `-Bends` to inspect a selected curved connector and its handles. Use `-Groups` to review aligned cards made from shapes, labels and registry icons, then see Find highlight the source label. Use `-Flow` to create a two-tier ticket flowchart from the branch action and check the editable PNG and SVG against the original Excalidraw export.

When opening an image-heavy drawing, the editor footer counts how many images in the current view have appeared. A repeated image counts once for each visible placement. A preview stays visible as finer detail loads. The image issues menu lists any failures and lets you retry them.

The first open after a preview format update may rebuild reduced images from the originals. CT keeps older previews separate. A detected read error or damaged preview triggers a fallback to verified original pixels. Zooming beyond the original resolution reuses the available pixels.

The editor shares image levels between visible panes. It submits at most 8 MiB of canvas pixels per egui frame, including repeated layout passes. Large levels upload a few rows at a time with overlapping source pixels for smooth filtering. A complete preview stays visible while finer pixels arrive. If two levels cannot fit together, CT temporarily uses a smaller cached preview. Other visible images stay resident. The 128 MiB texture budget keeps 120 MiB for complete images and reserves 8 MiB for replacements, even as you switch tabs. Provisional paste previews use up to 8 MiB separately while originals are being saved. Worker memory, driver allocations, source files and the disposable on-disk previews are separate from that budget.

Development builds optimize the canvas library, PNG 0.18, fdeflate, simd-adler32 and crc32fast. This adds compilation work on the first build and on changes to the library. The release profile is unchanged. To isolate encoding and decoding from frame times, run `cargo test --locked --offline -p cloud_terrastodon_excalidraw --lib -- canvas_raster::tests::palette_costs --ignored --nocapture --test-threads=1`. It checks the decoded pixels against five synthetic originals. To compare the previous development settings, insert `--config 'profile.dev.package.simd-adler32.opt-level=0' --config 'profile.dev.package.crc32fast.opt-level=0'` before the `--` test separator. These settings affect the build of other crates that use those PNG dependencies as well.

To measure and inspect the exact same synthetic images, run `./tools/review-canvas.ps1 -ImageBenchmark -Sizes 1640x900` after a debug build. This runs the ignored 4K benchmark, keeps its three drawings in a fresh temporary profile, captures each fitted to the actual editor viewport and takes a 100% detail view crossing an upload boundary and a 100% view of four neighboring screenshots. The final Overview capture shows those two details next to the 16-image drawing at its fitted zoom. The script checks the saved centers, sizes and zoom levels again after returning to Overview. The terminal prints the profile location, cold and warm timings, original decodes, bytes submitted and resident textures. Timing is CPU time in headless egui including tessellation. GPU presentation and OS clipboard latency are outside this test.

The same benchmark opens a portable copy in an empty library. Its first view decodes visible original images and builds reusable previews. The `portable-reopen` case uses a fresh egui context to show the effect of those previews. CT normally uses three image readers. On computers with more CPU cores, up to five additional readers can load small previews. Each extra reader checks the original PNG dimensions and encoded size against a 40 MiB source buffer allowance. Larger images and other formats still load through the regular readers.

For a longer 16 × 16 grid run, use the ignored test below. It prepares 256 different 3840 × 2160 screenshots, measures multiple zoom levels and display scales, and checks a cold portable import followed by a managed reopen. It only generates synthetic data. The default test uses an isolated temporary directory. Add `-Include256` to `./tools/review-canvas.ps1 -ImageBenchmark` to capture all four sizes in the real editor, including the fitted 256-image drawing and the 100% junction. The transfer script recognizes this set of fixtures. With `-StaticExports` it also verifies the original bytes of each image embedded in the SVG. Full-resolution PNG exports can take several minutes on the largest grid.

```powershell
cargo test --locked --offline -p cloud_terrastodon_ui_egui --lib -- canvas_benchmark::large_4k_contact_sheet --ignored --nocapture --test-threads=1
```

To measure the real CLI with those fixtures, use PowerShell 7.3 or later to run `./tools/measure-canvas-transfer.ps1 -ReviewRoot <review-directory>`. Supply the directory containing the review's `profile` folder. It reports wall time, CPU time and sampled process memory for each command. It also verifies the original image files, a copy and paste between temporary libraries, undo and redo. The printed transfer directory contains the exports and `measurements.csv`.

For a separate full-resolution PNG and SVG run, add `-StaticExports`. The script checks dimensions and writes sizes and SHA-256 hashes to `exports.csv`. Compare those receipts across builds using the same review directory. Full-size exports can take a minute or longer on a debug build.

Use `./tools/measure-canvas-transfer.ps1 -PasteBurst` to time concurrent pastes and saves. Supply `-Counts 1,16,16,16,64` to include repeat runs. Each count runs the headless desktop test in a fresh process with distinct synthetic 4K images. Open `measurements.csv` during a run to see each completed trial. It records the first visible image, halfway and final save times, frame percentiles and memory.

Frame numbers start at one. The `slowest_*` columns describe the slowest frame of the entire run. The `later_*` columns report the slowest frame after the first, even if startup took longer. A zero `later_frame` means there was only one frame. Each group reports the egui pass before tessellation, committed images, submitted texture bytes and timings for polling, painting, texture preparation and tessellation. The editor draws first, then the texture queue runs. Total frame time also includes egui overhead. Nearest-rank percentiles include startup. Clipboard capture and GPU presentation are excluded.

For full-color images, add `-FullColor` to `./tools/review-canvas.ps1 -ImageBenchmark` or `./tools/measure-canvas-transfer.ps1 -PasteBurst`. Each dashboard includes four dithered heat maps. The view benchmark reports how many source PNGs are indexed and how many are full color. It checks the image hashes on a portable round trip and compares a decoded image with the original pixels at each count. With `-Include256` the review keeps all four drawings. Use `-Counts 1,16,64,256` to measure the matching paste bursts.

To test a 32 × 32 grid, use the command below. It measures 1, 16, 64, 256 and 1,024 distinct screenshots. Each size includes a portable import into a second library and a managed reopen. Allow several minutes and at least 5 GiB of temporary space for limited colors. For full color, replace `thousand_4k_screenshots` with `thousand_full_color_4k_screenshots` and allow at least 12 GiB.

For the offscreen CLI review, run `./tools/review-canvas.ps1 -ImageBenchmark -Include1024 -FullColor -Sizes 1640x900,980x650`. This keeps the five synthetic drawings with their shared originals and previews. The optional transfer script recognizes all five drawings. It keeps several additional copies of the portable files and images in a separate directory, so check available space before starting it.

```powershell
cargo test --locked --offline -p cloud_terrastodon_ui_egui --lib -- canvas_benchmark::thousand_4k_screenshots --ignored --nocapture --test-threads=1
```

To isolate the cost of saving a revision from image processing, use the command below. It builds up to 1,024 distinct one-pixel sources. Each of nine edits per size adds a new image to the same starting document. The test compares every saved scene with direct Facet output and reopens it. Times are in milliseconds. The scene file includes the asset references. The separate revision and head writes are outside this measurement.

```powershell
cargo test --offline --locked --quiet -p cloud_terrastodon_excalidraw --lib -- canvas::canvas_store::tests::measure_managed_image_revisions --ignored --exact --nocapture --test-threads=1
```

Measure the edit itself with `cargo test --quiet --offline --locked -p cloud_terrastodon_excalidraw --lib -- canvas::canvas_store::tests::measure_drawing_edits --ignored --exact --nocapture --test-threads=1`. At each image count, the fixture applies nine fresh instances of each edit and times the content comparison separately. It checks every result by rebuilding the drawing from the in-memory scene. The **mixed** case moves a node from the official JSON Canvas sample among the images. The **last** case moves a box above the images. The **batch** case groups the sheet, adds a separate box, labels it and moves it, all as one undo step. These measurements exclude disk writes, image decoding, paint and GPU presentation.

Use `cargo test --quiet --locked --offline -p cloud_terrastodon_ui_egui --lib -- dragging_selected_4k_copies --ignored --nocapture --test-threads=1` to measure a selected group in the fitted 1024 × 760 editor. This test reuses one 4K asset at 16, 64, 256 and 1,024 placements to isolate selection and geometry work. At each size, it samples 100 warm frames and cancels that drag. Nine more drags commit. The release time includes egui tessellation. The through-save time includes the release and waiting for persistence. The test also reopens the drawing and checks undo and redo.

## Start a drawing

```powershell
$canvas = ct --output-format json excalidraw new 'Request flow' | ConvertFrom-Json
$id = $canvas.id
$actions = @'
[
  {"op":"shape","kind":"rectangle","bounds":{"x":0,"y":0,"width":180,"height":80}},
  {"op":"style","stroke":"#364fc7","fill":"#edf2ff"},
  {"op":"label","text":"New request"},
  {"op":"path","kind":"arrow","points":[[185,40],[250,10],[320,40]],"curved":true,"bind":true},
  {"op":"fit"}
]
'@
ct excalidraw edit $id --actions $actions
ct excalidraw show $id
ct excalidraw history $id
ct excalidraw undo $id
ct excalidraw redo $id
ct excalidraw show $id --revision 1
ct excalidraw rename $id 'Release decisions'
ct excalidraw copy $id 'Alternative layout' --revision 1
ct excalidraw export $id ./first-pass.excalidraw --revision 1
ct excalidraw export $id ./request-flow.excalidraw
```

Set `"bind":true` on an arrow or moved endpoint to snap to nearby, unlocked, unrotated shapes and images already in the drawing. CLI coordinates stay exact by default. The editor enables snapping by default. Moving a bound shape adjusts the tip and keeps intermediate bends in place. Moving the arrow alone detaches it. If an edit would change a locked element or its connections, CT rejects the entire edit and identifies the locked element. Duplicate an arrow with its targets to copy the connections too. JSON Canvas edges stay attached to their nodes. Move a connected node to reposition the edge. In the editor, dragging and resizing imported nodes snaps to integer coordinates for JSON Canvas export.

Select one unlocked, unrotated rectangle, ellipse or diamond. Run `ct excalidraw edit $id --actions '[{"op":"branch","direction":"down","count":3}]'` to add three children with attached arrows. The directions are `up`, `down`, `left` and `right`. Omit `count` for a single child. CT selects the first child so you can label it or keep branching. Children inherit the shape and paint. They start with empty labels and their own IDs. A branch uses editable bends, so moving a child can make the last segment diagonal.

To bend a straight arrow, select it and apply `{"op":"insert_point","index":1,"at":[125,80]}`. The new vertex is now point 1. Remove it with `{"op":"remove_point","index":1}`. Bends use world coordinates and retain labels and bindings. They are available on unrotated, unlocked lines and arrows. Elbows, fixed routes, JSON Canvas connections and freehand strokes keep their own point layout. Move both connected shapes together to carry an imported elbow, fixed route or rotated arrow with them. CT asks you to move the arrow separately to detach it if a single target edit would require rerouting.

Use `ct excalidraw edit $id --actions '[{"op":"select_all"},{"op":"group"}]'` to group a drawing. Grouping gathers the selected elements at the highest selected layer. Grouped elements move together when you select them with `select_groups`. Use `select` to edit a single member. Duplicate or paste creates independent group IDs. For grouping, select whole unlocked groups in the same frame. Excalidraw saves nested group membership. JSON Canvas group nodes describe areas and headings. Exporting Excalidraw membership to JSON Canvas requires `--allow-lossy` and drops those memberships.

To line up a row, select two or more shapes or groups and run `ct excalidraw edit $id --actions '[{"op":"align","direction":"vertical_center"}]'`. Each group moves together. If you select just one group, its direct members align while nested groups keep their layout. Labels and connected arrows follow their owners. A selected arrow attached at one end travels with its owner when they share a layout group. Its free end and bends count toward the group’s size. A fixed or rotated connector that would need rerouting blocks the edit. JSON Canvas nodes snap to the nearest integer position, so centers can differ by half a unit. For edge alignment with a native shape, CT chooses an edge position the JSON node can reach.

For even gaps, run `ct excalidraw edit $id --actions '[{"op":"distribute","direction":"horizontal"}]'` on a selection of at least three items or groups. Use `vertical` for a column. If the shapes overlap too much to leave gaps, CT spaces their centers and keeps the two outer centers fixed. Spacing preserves the layer order and the coordinates on the other axis.

Use `ct excalidraw edit $id --actions '[{"op":"layer","direction":"back"}]'` to send the current selection behind the other elements. Selecting several items keeps their relative order. Labels travel with the selected shape or arrow. A layer step passes a complete label and owner, group or frame. Select the whole group to move it. Use Excalidraw for layer changes inside an imported frame. JSON Canvas stores nodes and edges separately. Moving an edge behind a node requires loss consent to export as JSON Canvas.

For a faint background, select a screenshot and run `ct excalidraw edit $id --actions '[{"op":"layer","direction":"back"},{"op":"style","opacity":30}]'`. The editor changes opacity in steps of 10%. The CLI accepts any whole percentage. At 0% the element remains selectable.

Labels move and duplicate with their owner. Select a label by its ID to select its owner. Changing the width rewraps the original words, preserving deliberate line breaks. Narrow boxes grow to fit. Arrow labels stay at the midpoint along the path. A JSON Canvas export with loss enabled carries the text as group and edge labels, losing exact placement, font and style.

One edit command is one undoable batch. Failure leaves the prior drawing intact. Every insertion selects the new element. Use `show` for IDs and the current view. Use `restore ID REVISION` to recover a prior version as a new undoable step. Undo and redo survive a restart. A new edit after undo starts a branch. Older revisions remain available through `history`.

Use **More → Rename drawing** or `ct excalidraw rename ID TITLE` to change the name in your library. The address, original source file, last-edit time, current view and drawing history stay the same. Undo still applies to the previous drawing edit.

Use **Export → Copy in CT** or `ct excalidraw copy ID TITLE` to make an independent drawing inside the current library. A copy starts at revision zero with the same viewport and original image data. Its edits and history stay separate.

The **Revision** selector in **Export** follows the version selected in **History**. Choose **Use current** to return to the latest version. Earlier versions share the last saved viewport of this drawing. The undo timeline records changes to content, so there is no separate historical camera position. Exporting an earlier revision leaves the current drawing and redo chain intact.

For an account with zero or more orders, draw an arrow from Account to Order. Select it and set its two ends in a single edit.

```powershell
ct excalidraw edit $id --actions '[{"op":"arrowhead","at":"start","shape":"cardinality_exactly_one"},{"op":"arrowhead","at":"end","shape":"cardinality_zero_or_many"}]'
```

Use `arrow`, `bar`, `circle`, `triangle`, `diamond`, `circle_outline`, `triangle_outline` or `diamond_outline`. For relationship diagrams use `cardinality_one`, `cardinality_many`, `cardinality_one_or_many`, `cardinality_exactly_one`, `cardinality_zero_or_one` or `cardinality_zero_or_many`. Clear the start with `{"op":"arrowhead","at":"start","shape":null}`. The editable Excalidraw file retains older `dot` and `crowfoot_*` spellings until that end is edited. When selecting arrows, **Mixed** means the markers at that end differ. **Other** means the editable file contains a marker CT cannot draw. CT warns about these markers and hides them in previews. Choosing **None** explicitly removes a marker. JSON Canvas supports only plain arrows and undecorated ends. Other markers become arrows with `--allow-lossy`.

To review a generated example in the real app and compare the PNG and SVG exports, run `./tools/review-canvas.ps1 -Arrowheads -Sizes 1420x860,980x650` after building the debug executable.

## Find a label or reference

Find ignores case and treats punctuation literally. It starts at a visible match when possible. Named Excalidraw frames come first, then text and captions from top to bottom. Within a row CT moves from left to right. A wrapped label still matches the original phrase. Each matching element is one stop. Hover over the count to read the original wording and see repeated occurrences. CT searches local text, including JSON Canvas captions and the displayed address of a CT reference. It never visits a link, runs the command or reads text inside an image.

```powershell
$hits = @(ct --output-format json excalidraw find $id 'new request' | ConvertFrom-Json)
if ($hits.Count) {
    $action = ConvertTo-Json -Compress -InputObject @(@{op='reveal'; id=$hits[0].id})
    ct excalidraw edit $id --actions $action
}
ct excalidraw find $id 'new request' --revision 1
```

For text starting with a dash, put the options first and separate the text with `--`. For example, `ct excalidraw find --revision 1 $id -- '--review'` searches for the literal word `--review`. The CLI address inserts the separator automatically.

`find` returns the element ID, wording, occurrence count and bounds. It does not change the view. In the editor or with `reveal`, a legible match already in view stays put. A distant or tiny match moves into view without changing the selection or adding an undo step. CT saves that viewport. A match from an older revision can be revealed in the current drawing only if its element still exists. The window route opens Find in a managed drawing and takes the rest of the route as a single line of text, including any slashes. If you leave the drawing before it finishes loading, CT cancels the pending jump. The query stays out of saved tab routes.

## Semantic actions

Each action is a JSON object. World coordinates are independent of zoom. New shape bounds use positive width and height. See [the CLI smoke test](../tools/verify-canvas.ps1).

| `op` | Fields | Result |
| --- | --- | --- |
| `shape` | `kind` and `bounds` | Add a rectangle, ellipse or diamond |
| `branch` | `direction`, optional `count` | Attach one or more child shapes to the selected box, diamond or ellipse in a single edit |
| `path` | `kind`, `points`, optional `curved`, `bind` | Add an arrow, line or freedraw path using absolute point pairs |
| `text` | `at`, `text` | Add independent multiline text |
| `label` | `text` | Create or edit an attached label on the selected shape or arrow. An empty string removes the label |
| `unbind_label` | — | Detach the label and select it as independent text |
| `reference` | `at`, `address` | Add a card with one line of inert CT address text |
| `set_reference` | `address` | Change one selected CT reference. File and URL nodes stay read-only |
| `select` | `ids` | Select specific members, or pass an empty array to clear the selection |
| `select_groups` | `ids` | Include the other unlocked members of each outermost group |
| `select_area` | `bounds`, optional `extend` and `individual` | Select items intersecting the box. Use `extend` to add to the current selection and `individual` to omit other group members |
| `group`, `ungroup` | — | Group whole items or remove one outer grouping level |
| `align` | `direction` | Align to `left`, `right`, `top`, `bottom`, `horizontal_center` (shared x) or `vertical_center` (shared y) |
| `distribute` | `direction` | Space at least three shapes or groups in the `horizontal` or `vertical` direction |
| `select_all` | — | Select all unlocked elements |
| `move`, `duplicate` | `delta` | Translate or duplicate the selection |
| `layer` | `direction` | Move the selection one step with `backward` or `forward`, or all the way with `back` or `front` |
| `resize` | `bounds` | Set the selected shape's position and dimensions |
| `set_point` | `index`, `at`, optional `bind` | Move one path vertex by zero-based index |
| `insert_point` | `index`, `at` | Bend a line or arrow by inserting a new point immediately before an existing noninitial point |
| `remove_point` | `index` | Remove one interior vertex. Existing endpoints and attachments stay in place |
| `set_text` | `text` | Change selected independent text, JSON Canvas text, group heading or edge caption. An empty caption removes it |
| `style` | Optional `stroke`, `fill`, `weight`, `rounded`, `opacity` | Set hex colors, stroke width, rounding or opacity as a whole percent from 0 to 100 |
| `arrowhead` | `at` (`start` or `end`), `shape` | Change just one end of the selected arrows. Use JSON `null` for a plain endpoint |
| `delete` | — | Remove the selection from the visible scene |
| `view` | `viewport` with `center`, `zoom`, `size` | Set the visible area and last-open preview without a new revision |
| `reveal` | `id` of a live element | Bring a label, caption or element into the viewport |
| `fit` | Optional `selection`, `zoom_in` | Frame all or selected elements |

CT never runs an address in a drawing. The reference dialog trims surrounding horizontal spaces and preserves spaces inside the address. Pasting multiple lines keeps them visible for correction. The CLI requires the exact single-line address without surrounding whitespace.

CT saves the full text in an ordinary Excalidraw text element with `customData.ctReference`. The editor and static exports shorten long addresses to fit their cards. Narrow, short or rotated elements may display as text. If another editor changes the wording independently of the stored address, CT disables reference editing to preserve both.

A JSON Canvas export of a CT reference uses a standard text node with its complete address and the optional boolean field `ctResourceReference`. The first conversion from Excalidraw needs `--allow-lossy`. A tool that removes the field leaves readable text. CT never infers a reference from the text alone.

## Move a selection between drawings

Select elements, then press **Ctrl+C** to copy or **Ctrl+X** to cut. In the destination drawing, move the pointer to the desired center and press **Ctrl+V**. CT uses the Excalidraw clipboard JSON format. Ordinary text pastes as text. Pasted IDs are new. Labels, images and connections within the selection travel with it. External arrow endpoints detach. Include both endpoint nodes when copying a JSON Canvas edge. CT fits overflowing pasted labels where possible. When fitting could move a locked or fixed connector or its locked label, CT keeps the sender’s box and text layout. Such a label may still extend outside its box.

The CLI can transfer the same selection through a new file. These commands leave the OS clipboard alone.

```powershell
ct excalidraw edit $id --actions '[{"op":"select_all"}]'
ct excalidraw copy-elements $id ./selection.json
ct excalidraw paste-elements $otherId ./selection.json --x 420 --y 180
```

Use `copy-elements --cut` to remove the selection after the destination accepts it. Cut and paste are undoable. Copying includes original image data, even when the element is cropped. Unlike an entire drawing export, it omits app state, deleted elements and unrelated images. Use `import` to retain document-level metadata.

## Images and icons

```powershell
ct excalidraw shortcuts
ct excalidraw shortcuts 'arrow'
ct excalidraw shortcuts 'distribute vertical'
ct excalidraw icons 'strg acct'
ct excalidraw icon $id AzureStorageAccountIcon --x 390 --y 40 --width 76
ct excalidraw image $id ./screenshot.png --width 800
ct excalidraw images $id --current-view
ct excalidraw images $id --revision 1
ct excalidraw export $id ./viewport.png --current-view --scale 2
ct excalidraw export $id ./diagram.svg --embed-scene
```

Paste a screenshot with `Ctrl+V` over the editor or choose **More → Paste image**. The image appears as a preview while CT saves its pixels. You can pan, zoom or queue more images while it works. Finish saving before changing a shape. Undo follows the order in which you pasted. If your clipboard contains both text and an image, choose **More → Paste image** for the picture. CT can encode three images and capture one more at the same time. If Windows reports that the clipboard changed during capture, copy the intended image and paste it again. When the Windows change counter is unavailable, keep the clipboard unchanged until the preview appears.

Large clipboard images with up to 256 distinct colors can use a lossless PNG palette. Transparency is part of the color, including RGB values under fully transparent pixels. If a new color exceeds the palette, CT keeps all four channels for every pixel. Dropped and imported files keep their exact original bytes. To compare the two encodings on synthetic text, charts, gradients, transparency and dithering, run the following command.

```powershell
cargo test --locked --offline -p cloud_terrastodon_excalidraw --lib -- palette_costs --ignored --nocapture --test-threads=1
```

`image` accepts PNG, JPEG (including JFIF), GIF, WebP, BMP and ICO. CT checks the file contents before inserting the image. Animated images display and flatten to a still. The editable Excalidraw export, embedded scene and JSON Canvas asset folder retain the original bytes, including animation. AVIF and arbitrary SVG file insertion are unsupported. You can still use SVG icons and import SVG drawings with embedded scenes.

`images` checks the original sources for a drawing. It returns the element IDs that use each source, its format and size or the reason it could not be read. Add `--current-view` to check the saved viewport, `--revision N` to check an earlier version, or both. This can take longer than loading a thumbnail. The check reads each distinct original once and leaves the preview cache unchanged.

Use `icons` for fuzzy search and pass the exact returned key to `icon`. Image and icon widths must be positive and finite, in world units. The optional `--x` and `--y` coordinates can be negative. Each omitted coordinate defaults to that axis of the saved viewport center. The original image remains available for portable export. CT icons retain their original artwork and separate terms. See [Azure](../crates/iconography_azure/ASSETS.md) and [Azure DevOps](../crates/iconography_azure_devops/ASSETS.md) provenance.

If an image fails to load, open the **image issues** menu at the bottom of Editor. **Preview only** means CT could show a reduced image while the original failed to load. The menu identifies each affected element and explains the problem. After correcting the source, choose **Retry visible images**. A preview cannot replace a missing original during export.

PNG and SVG draw the complete scene by default. Use `--current-view` for the saved viewport and `--scale` for the output size. PNG produces visible pixels. CT renders it in strips, reusing image readers and processed pixels within a shared 64 MiB allowance. Images too large to retain can take longer to export. SVG clipping can leave an entire source image inside the file. Both approximate hand-drawn strokes, fonts, complex SVGs and bindings.

**Review before sharing.** `--embed-scene` includes the full editable document, original assets and deleted or offscreen content. Leave it off when only visible pixels should be shared and choose PNG.

## Find and exchange drawings

`ct excalidraw list` returns `documents` in last-edit order and reports any unreadable entries under `errors`. Expand the warning in **Overview** for details. Healthy drawings remain available. Refresh after fixing a damaged file.

`folders` starts empty. Use `add-folder PATH`, `discover` and `remove-folder PATH`. Discovery recurses only inside those folders. CT records the resolved path, including any links or junctions in it. A saved location that later points elsewhere needs to be selected again. Scans skip nested links and junctions. Windows files or directories marked for recall are counted and skipped to avoid downloading them. Other local files are inspected for a scene. Unrelated JSON objects are ignored, and unreadable or malformed drawing objects are reported. Removing a folder only changes the list. Use `import PATH` to import a file directly.

- **Excalidraw** (`.excalidraw`, `.json`) preserves unmodeled properties, unsupported element records, original image bytes and tombstones. Review the full file before sharing. Hidden records and their assets may still be present. The separate CT revision history is omitted. On import, ASCII whitespace and missing padding in a base64 image are accepted. A malformed base64 payload stops the import and names the image. Unsupported URL forms are retained without opening them. A read-only or unavailable preview cache can slow display, but the original image remains available for export.
  - When CT reads a local drawing or selection file, it can load large embedded screenshots one at a time. Leave the source in place until the import finishes. Escaped image strings, embedded PNG or SVG scenes and unusual metadata can still require the full document in memory. Reopening a managed drawing reads its smaller scene and loads image detail as needed.
- **JSON Canvas** (`.canvas`) preserves the node and edge records from imported [JSON Canvas 1.0 files](https://jsoncanvas.org/spec/1.0/). File paths, backgrounds and URLs remain references. Their targets are never loaded automatically. See [reopening with images](#reopen-a-json-canvas-drawing-with-images) for the explicit companion import. Converting a drawing with other shapes, free endpoints or fractional coordinates requires `--allow-lossy`. Nodes use integer geometry, paths are rerouted, and unsupported styles may be lost. CT reports any integer rectangle it cannot represent exactly on import. Keep the exported `.canvas.assets` directory alongside its drawing.
  - Select a group heading or connector and press **Enter** to change the caption. Clear it to remove it. Connectors follow node sides and carry their captions at the midpoint of the rendered path.
  - Select a text card and press **Enter** for the full source. The preview wraps lines and shows simple Markdown list links by name. Overflow is clipped to the card. A clipped preview or shortened link leaves the stored text intact. General Markdown formatting and group background images are not rendered.
- **Embedded images** use the scene stored inside an Excalidraw PNG or SVG. The flattened image itself is never used as a substitute for missing metadata.

## Reopen a JSON Canvas drawing with images

Keep the original filename and its matching folder together when moving a CT export. For `map.canvas`, the folder is `map.canvas.assets`. On **Overview**, enter the path and choose **Import with images**. **Folders** offers the same action beside a discovered JSON Canvas file.

```powershell
ct excalidraw import ./map.canvas --with-assets
```

CT reads only matching file nodes whose names contain the complete content hash and a supported image extension. Each original is verified and copied into the active profile once, including icons and repeated images. A missing or changed companion stops this import before a drawing is added. Choose a folder whose contents are available locally. CT checks folder identity and image hashes even when another editor has a file open. Links, junctions and files marked for cloud recall cannot supply companion images.

**Import**, dropping a drawing on **Overview**, and `ct excalidraw import ./map.canvas` keep all files as references. Use these choices for a drawing with no companion folder. Neither mode searches for other files or opens URLs. After restoring images, exporting to a new `.canvas` filename also creates a matching folder with the originals.

CT checks and stages the originals before creating the folder, then publishes the drawing last. If an original is missing or damaged, fix the source and try the same export path again. If a disk error interrupts the final renames, CT identifies any partially published folder. Its files stay in place. Choose a new name for the next export.

See [the implementation ledger](plans/native-canvas.md) for evidence and limitations.
