# Native canvas editor

Use `ct excalidraw` for local drawings. The CLI and desktop editor share a managed library in the active CT profile. An import creates a new document with its own history. It never edits the selected file. An export needs a new destination. No cloud account is needed.

## Try it in a minute

1. Choose **Excalidraw → Overview → New canvas**. Press **R**, drag a box, press **Enter**, type a label and press **Enter** again to save.
2. With the box selected, hold **Ctrl**, press **Down** three times and release **Ctrl**. Press **Ctrl+Z** to undo all three branches together.
3. Press **A** to draw an arrow. Press **A** again for a curve, click several points and press **Enter**. Use **Ctrl+V** for a screenshot or **Alt+Q** to search for an icon.
4. Press **Shift+1** to fit the drawing. Pan or zoom to the area you want to see in **Overview**. Open **Export** and choose a new filename to share a copy.

**Sharing a detail?** Choose a PNG of the current view with the scene embedding option off. An editable export can include deleted records, complete source images and content outside the viewport.

[Keyboard controls](#keyboard-controls) · [CLI example](#start-a-drawing) · [Action fields](#semantic-actions) · [Images and icons](#images-and-icons) · [Formats and discovery](#find-and-exchange-drawings) · [Benchmarks](native-canvas-benchmarks.md)

## Open the desktop editor

To try a local build, run these commands from the checkout in PowerShell. The launch command skips cloud authentication. For the examples below, use `.\target\debug\cloud_terrastodon.exe` in place of `ct` to run this build.

```powershell
cargo build --locked --bin cloud_terrastodon
.\target\debug\cloud_terrastodon.exe egui --auth-source none
```

Select **Excalidraw** in the main navigation. In a compact window, scroll the icon column to the yellow pencil on a purple outline. Drag it higher in the column to keep it in reach. **Overview** lists recently edited drawings. Each row shows the last zoom level and a preview of the area you left open. Hover over the thumbnail to enlarge that same view, including its empty space.

Use **Folders** to configure discovery roots, then **Scan folders**. New drawings and imported copies open in **Editor**. If you navigate away before the operation finishes, CT opens the result in a background tab. When two panes show the same drawing, the selected pane sets the saved viewport. Both panes share the center and zoom.

**Export** creates a separate file. **History** previews any saved revision without replacing the drawing. Choose **Saved viewport** to compare the same location across revisions. **Restore** adds another undoable edit.

### Drop a file

- Drop one drawing on **Overview** to import an editable copy. PNG or SVG imports require a valid embedded scene.
- Drop a folder on **Folders** to fill the path, then choose **Add folder** and **Scan folders** separately.
- Drop PNG, JPEG, GIF, WebP, BMP or ICO files on **Editor** to place them as images, including when a PNG happens to contain a drawing. Multiple images form a grid with a separate undo step per file. When CT cannot read one of those files, it reports each failure and continues with the remaining images. Each insertion uses the same placement and original-byte storage as `ct excalidraw image`.

### Save, recover and reopen

The **CLI** address follows your view. Choose a past revision to copy its inspection command. Enter a matching destination on **Export** to copy a command with that exact revision and the selected options. The viewport is always the latest one saved for the drawing. Copying a command leaves it up to you when to run it.

If you edit the drawing from the CLI, CT checks for changes as you use the window. Use **Refresh** for an immediate reload of a saved drawing. Offscreen windows launched with `--background-size` also check for changes while waiting for commands. Your export path, History selection and undismissed messages stay in this CT session when a drawing reloads. Restarting CT resets those temporary choices. Your drawings, selection, history, viewports and discovery folders remain available.

The editor saves gestures automatically. Selection and view changes are saved separately from content edits. Undo and redo keep the current selection wherever its elements are still editable. Restoring an older revision starts with no selection.

A concurrent edit from another window or the CLI can interrupt saving. If that happens, CT stops the queue and reports how many later actions were skipped.

- **Keep these changes in a new drawing** saves what you see, including an image, icon or cut that was ready to save when the conflict occurred. An unfinished label, text edit or multi-click path reopens on the recovered copy. Finish it to save a separate undoable edit.
- **Discard unsaved changes and reload** opens the newer version and drops any unfinished input. Repeat any skipped actions on your chosen copy.

Normal window close waits for queued writes and flushes a recent pan or zoom immediately. If an unfinished path, changed text or save conflict needs attention, CT returns to the drawing. If a paste or export fails after you request close, CT shows the error before the window can close.

If you cancel a save from CT’s background work list, a write already in progress finishes. Later actions stop. Keep a copy if CT offers recovery, then repeat any interrupted commands. A forced stop or crash can still lose in-flight work.

While images are being saved you can pan, zoom, fit the current drawing and paste more images or text. Other edits are unavailable until the operation finishes. Undo and redo ignore unfinished paths, drags and open dialogs. Finish a path before pasting. Switching tools commits a path with at least two points.

## Keyboard controls

Click inside the editor before using its shortcuts. Press **?** to search the list.

| Task | Controls |
| --- | --- |
| Find text | **Ctrl+F** or **More → Find in drawing**. Press Enter or Down for the next result, Shift+Enter or Up for the previous one. Press Escape to close Find |
| Zen mode | **Alt+Z** or **More → Zen mode** hides the drawing tools and resource navigation. Use the same shortcut or **Exit Zen** to restore them. The choice stays with this drawing until CT exits |
| Search shortcuts | Press **?** or open **More → Keyboard shortcuts**. Search by action or key, including `?` or `Ctrl+-`. Press Escape or choose **Close** to return to your drawing |
| Rename a drawing | **More → Rename drawing**, type a new name and press Enter. Escape cancels |
| Select or move | V or 1, drag a selection box, Shift+click to add or remove, Alt+drag to copy |
| Group or ungroup | Ctrl+G or Ctrl+Shift+G, also available in **More**. Click a group to select it. Ctrl+click or double-click to choose one member. Ctrl+drag a box to select individual members |
| Align a selection | Ctrl+Shift+Left, Right, Up or Down aligns the corresponding edge. **More → Align & distribute** also offers horizontal and vertical centering |
| Space evenly | Alt+H for horizontal gaps or Alt+V for vertical gaps, also in **More → Align & distribute** |
| Draw a box, diamond or ellipse | R or 2, D or 3, O or 4. Hold Alt to draw from the center, Shift for equal sides, or both |
| Grow a flowchart | Select one box, ellipse or diamond. Hold Ctrl and press an arrow key. Press the same arrow again for each sibling or change direction to start over. Holding the arrow down adds just one. Release Ctrl to add them together, or press Esc to cancel. **More → Add branch** adds one child |
| Draw an arrow or line | A or 5, L or 6. Drag once or click a series of points. Press Enter, click the last point again or double-click to finish |
| Change the text font | Select any combination of text and labelled shapes. One choice updates all editable text in the selection. Choose **Excalifont**, **Sans**, **Sketch** or **Mono** in the floating Style window. The **Style** button hides or restores the window. The CLI action is `{"op":"set_font","family":"Sketch"}` |
| Pick a custom color | Click the last swatch in **Stroke** or **Fill** to open the color picker. New shapes remember the last outline and fill choices in this editor. New text and new shape labels share the last font choice. |
| Choose a stroke pattern | Select shapes, lines or arrows. In **Style**, choose **Solid**, **Dashed** or **Dotted** |
| Change an arrowhead | Select one or more arrows, then **Style → Start** or **Style → End**. Hover a sample for its name. Use **More → Style** if the footer is narrow |
| Connect shapes or images | Finish near a highlighted edge. Filled endpoint handles stay attached as the target moves. Hold Ctrl when finishing or dragging an endpoint to leave it free |
| Smooth an arrow | Press A again while Arrow is active, or choose Curve. Drag a selected path's vertex to edit it |
| Add a bend | Select a line or arrow and drag a pale midpoint handle. Return to the starting point or press Esc during the drag to cancel. Zoom in for handles on short segments. A handle behind a label appears when you hover |
| Move or remove a bend | Click an interior vertex. Nudge it with arrow keys, hold Shift for larger steps, press Delete or Backspace to remove the bend, or Esc to select the whole path again |
| Draw freehand or erase | P, X or 7 for freehand and E or 0 to erase |
| Write or edit text | Press T or 8 and click, or double-click a blank spot. Type directly on the canvas. Enter or clicking away saves, Shift+Enter inserts a line break and Esc cancels |
| Label a shape or arrow | Select it and press Enter, double-click it or click it with the Text tool. Clear an existing label and press Enter to remove it. Alt+click with Text adds separate text. **More** offers **Unbind label** and **Remove label** |
| Insert imagery | Drop raster images, paste with Ctrl+V, or use 9 for a path |
| Insert a CT icon | Alt+Q, type a few letters, use the arrow keys and Enter |
| Insert a CT reference | Drag a tab or a supported navigation link onto the drawing, or use Link. The original tab stays open. Double-click a recognized card or choose **Open resource** to navigate |
| Edit a CT reference | Select a card and press Enter. Use Ctrl+A and Ctrl+C in the field to copy the complete address. Escape cancels |
| Keep drawing with the chosen tool | Q |
| Move or resize | Arrow keys nudge a selection. Shift increases the step to 10. Drag an edge to change one dimension or a corner to change both. Alt keeps the center fixed. Shift keeps the proportions of shapes and frees the proportions of images |
| Crop a screenshot | Select it and press Enter, double-click the image, or choose **Crop**. Drag a handle to trim or extend the frame. Hold Shift to keep the proportions, or Alt to keep the center fixed |
| Reposition or restore | Drag inside the crop to slide the image. Hold Shift to move on one axis. Double-click a handle to restore that edge or corner. Hold Alt during the double-click to restore the opposite side too |
| Finish cropping | Release the pointer to save one edit. Press Esc during a drag to cancel just that drag. Enter, Esc, **Done**, or a click outside the image leaves crop mode |
| Flip an image | Shift+H mirrors horizontally. Shift+V mirrors vertically. In a narrow crop toolbar, open **Flip** for both actions |
| Copy or paste style | **Ctrl+Alt+C** copies the first selected element’s paint. **Ctrl+Alt+V** applies it to the current selection in any open drawing. Both commands are in **Style** |
| Copy, cut or paste | Ctrl+C, Ctrl+X or Ctrl+V over the drawing. Pasted elements center on the pointer |
| Fade an element or a selection | **Style → Opacity** changes the selected elements and their attached labels in one step. Drag the slider to preview a change. The label shows the shared percentage or **Mixed**. Use 100% to restore full opacity |
| Duplicate, select all or delete | Ctrl+D, Ctrl+A or Delete |
| Move backward or forward one layer | Ctrl+[ or Ctrl+] or **More → Layer**. Add Shift to send to the back or bring to the front. On macOS use Command and add Option for the back or front |
| Pan or zoom | Space+drag, middle drag, H or scroll to pan. Ctrl+scroll zooms at the pointer. Ctrl with + or − zooms in or out. Ctrl+0 resets zoom. These commands take priority if the same key also acts as a bracket on another keyboard layout |
| Frame content | Shift+1 for the drawing, Shift+2 for the selection or Shift+3 to allow zooming in on the selection |
| Open a drawing | Ctrl+O in Editor or Overview selects the local drawing path. You can also choose **More → Open drawing**. Type a path and press Enter to import a new managed copy |
| Save an editable copy | Ctrl+S or **More → Export → Save Excalidraw copy** opens Export for the current drawing. Choose a new filename and confirm the export |
| Copy as PNG | Shift+Alt+C or **More → Copy as PNG** copies the selected items and their labels. With no selection it copies the full drawing |
| Export an image | Ctrl+Shift+E or **More → Export → Export PNG** opens PNG settings for the current drawing. Choose **Export SVG** for vector output |
| Save JSON Canvas | **More → Export → Export JSON Canvas** opens conversion settings. Check any warnings before allowing a lossy conversion |
| Undo or redo | Ctrl+Z, Ctrl+Shift+Z or Ctrl+Y |

### Navigate a running window

Use the process ID from your own running CT window for scripted navigation. The following commands target the current tab. Omit `--current` to open a new tab.

```powershell
ct agent window navigate excalidraw --current --pid $windowId
ct agent window navigate excalidraw/folders --current --pid $windowId
ct agent window navigate excalidraw/import --current --pid $windowId
ct agent window navigate "excalidraw/$id/editor" --current --pid $windowId
ct agent window navigate "excalidraw/$id/find/New request" --current --pid $windowId
ct agent window navigate "excalidraw/$id/zen" --current --pid $windowId
ct agent window navigate "excalidraw/$id/zen/off" --current --pid $windowId
ct agent window navigate "excalidraw/$id/crop" --current --pid $windowId
ct agent window navigate "excalidraw/$id/export" --current --pid $windowId
ct agent window navigate "excalidraw/$id/export/excalidraw" --current --pid $windowId
ct agent window navigate "excalidraw/$id/export/png" --current --pid $windowId
ct agent window navigate "excalidraw/$id/export/png/selection" --current --pid $windowId
ct agent window navigate "excalidraw/$id/export/svg" --current --pid $windowId
ct agent window navigate "excalidraw/$id/export/canvas" --current --pid $windowId
ct agent window navigate "excalidraw/$id/history" --current --pid $windowId
```

The `excalidraw/import` route selects the path field on Overview without reading a file. For direct import, use `ct excalidraw import`.

The plain Export route keeps your selected revision. Add `/excalidraw`, `/canvas`, `/png` or `/svg` to prepare that format from the current revision. The editor shortcuts do the same. They open the form without writing a file. Check the destination, viewport and embedding options before exporting. Use `ct excalidraw export` for a direct file export.

The crop route opens crop mode for the selected embedded raster. If the image is fully offscreen, CT shows it once. A visible image keeps its current view. Entering this mode never changes the saved image. Select one with `ct excalidraw edit` first. Find and crop mode are temporary controls on the Editor tab.

See [visual checks and performance fixtures](native-canvas-benchmarks.md) to run the same commands in an isolated offscreen window and capture layouts.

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

### Connect, arrange and style elements

Set `"bind":true` on an arrow or moved endpoint to snap to nearby unlocked shapes and images, including rotated ones. Cropping or flipping a rotated image keeps a bound tip on the corresponding edge of its frame. CLI coordinates stay exact by default. The editor enables snapping by default. Moving a bound shape adjusts the tip and keeps intermediate bends in place. Moving the arrow alone detaches it. If an edit would change a locked element or its connections, CT rejects the entire edit and identifies the locked element. Duplicate an arrow with its targets to copy the connections too. JSON Canvas edges stay attached to their nodes. Move a connected node to reposition the edge. In the editor, dragging and resizing imported nodes snaps to integer coordinates for JSON Canvas export.

Select one unlocked, unrotated rectangle, ellipse or diamond. Run `ct excalidraw edit $id --actions '[{"op":"branch","direction":"down","count":3}]'` to add three children with attached arrows. The directions are `up`, `down`, `left` and `right`. Omit `count` for a single child. CT selects the first child so you can label it or keep branching. Children inherit the shape and paint. They start with empty labels and their own IDs. A branch uses editable bends, so moving a child can make the last segment diagonal.

To bend a straight arrow, select it and apply `{"op":"insert_point","index":1,"at":[125,80]}`. The new vertex is now point 1. Remove it with `{"op":"remove_point","index":1}`. Bends use world coordinates and retain labels and bindings. They are available on unrotated, unlocked lines and arrows. Elbows, fixed routes, JSON Canvas connections and freehand strokes keep their own point layout. Move both connected shapes together to carry an imported elbow, fixed route or rotated arrow with them. CT asks you to move the arrow separately to detach it if a single target edit would require rerouting.

Use `ct excalidraw edit $id --actions '[{"op":"select_all"},{"op":"group"}]'` to group a drawing. Grouping gathers the selected elements at the highest selected layer. Grouped elements move together when you select them with `select_groups`. Use `select` to edit a single member. Duplicate or paste creates independent group IDs. For grouping, select whole unlocked groups in the same frame. Excalidraw saves nested group membership. JSON Canvas group nodes describe areas and headings. Exporting Excalidraw membership to JSON Canvas requires `--allow-lossy` and drops those memberships.

To line up a row, select two or more shapes or groups and run `ct excalidraw edit $id --actions '[{"op":"align","direction":"vertical_center"}]'`. Each group moves together. If you select just one group, its direct members align while nested groups keep their layout. Labels and connected arrows follow their owners. A selected arrow attached at one end travels with its owner when they share a layout group. Its free end and bends count toward the group’s size. A fixed or rotated connector that would need rerouting blocks the edit. JSON Canvas nodes snap to the nearest integer position, so centers can differ by half a unit. For edge alignment with a native shape, CT chooses an edge position the JSON node can reach.

For even gaps, run `ct excalidraw edit $id --actions '[{"op":"distribute","direction":"horizontal"}]'` on a selection of at least three items or groups. Use `vertical` for a column. If the shapes overlap too much to leave gaps, CT spaces their centers and keeps the two outer centers fixed. Spacing preserves the layer order and the coordinates on the other axis.

Use `ct excalidraw edit $id --actions '[{"op":"layer","direction":"back"}]'` to send the current selection behind the other elements. Selecting several items keeps their relative order. Labels travel with the selected shape or arrow. A layer step passes a complete label and owner, group or frame. Select the whole group to move it. Use Excalidraw for layer changes inside an imported frame. JSON Canvas stores nodes and edges separately. Moving an edge behind a node requires loss consent to export as JSON Canvas.

To draw a dashed connector, select the arrow and run `ct excalidraw edit $id --actions '[{"op":"style","pattern":"dashed"}]'`. Shapes, lines and arrows accept `solid`, `dashed` and `dotted`. Arrowheads stay solid. Zoomed far out, the editor and PNG show a continuous stroke when each repeat takes less than two physical pixels. SVG keeps the pattern at every scale. JSON Canvas drops dash patterns with `--allow-lossy`. If a file uses a stroke pattern CT cannot read, you’ll see a warning and a solid preview. Choosing a supported pattern replaces the original value.

To switch from sharp bends to curves, select a regular line or arrow and choose **Style → Round**. The same control rounds rectangles and diamonds. The CLI equivalent is `ct excalidraw edit $id --actions '[{"op":"style","rounded":true}]'`. Choose **Sharp** or pass `false` to reverse it. Elbow connectors and JSON Canvas edges have their own routing.

For a faint background, select a screenshot and run `ct excalidraw edit $id --actions '[{"op":"layer","direction":"back"},{"op":"style","opacity":30}]'`. The editor and CLI accept whole percentages. A slider drag produces a single undo step. At 0% the element remains selectable.

Labels move and duplicate with their owner. Select a label by its ID to select its owner. Changing the width rewraps the original words, preserving deliberate line breaks. Narrow boxes grow to fit. Arrow labels stay at the midpoint along the path. A JSON Canvas export with loss enabled carries the text as group and edge labels, losing exact placement, font and style.

### Reuse a style

Select the source and choose **Style → Copy style**. Select the destination in this drawing or another one and choose **Style → Paste style**. The style lasts for this app session. Your system clipboard stays unchanged. Paste style does nothing until you copy a style.

For the CLI, select a source and a destination in their respective drawings. This example applies the paint to the current destination selection in one undoable edit. PowerShell's `Out-String` keeps the JSON array together.

```powershell
$style = ct --output-format json excalidraw copy-style $sourceId | Out-String
ct excalidraw edit $destinationId --actions $style
```

Use `copy-style $sourceId --element $elementId` to leave the source selection alone. You can add `--revision 1` to sample an older revision. Find an element ID with `show $sourceId --revision 1`.

The first selected element in drawing order supplies the paint. Shapes and paths exchange colors, width, stroke pattern, fill style, roughness and rounding. Arrowheads transfer between arrows. Attached labels exchange their own ink and opacity when both elements have a label. Cards and text use ink and opacity. Images exchange only opacity. CT keeps the target's words, font settings, position, image data and address.

After building the debug executable, run `./tools/review-canvas.ps1 -Styles -Sizes 1420x860,980x650,760x550` to compare three layouts of a publishing diagram. The script copies paint from one return arrow to the other, exports the scene as Excalidraw and as editable PNG and SVG, then checks that both images recover the same scene.

### Revisions and copies

One edit command is one undoable batch. Failure leaves the prior drawing intact. Every insertion selects the new element. Use `show` for IDs and the current view. Use `restore ID REVISION` to recover a prior version as a new undoable step. Undo and redo survive a restart. A new edit after undo starts a branch. Older revisions remain available through `history`.

Use **More → Rename drawing** or `ct excalidraw rename ID TITLE` to change the name in your library. The address, original source file, last-edit time, current view and drawing history stay the same. Undo still applies to the previous drawing edit.

Use **Export → Copy in CT** or `ct excalidraw copy ID TITLE` to make an independent drawing inside the current library. A copy starts at revision zero with the same viewport and original image data. Its edits and history stay separate.

The **Revision** selector in **Export** follows the version selected in **History**. Choose **Use current** to return to the latest version. Earlier versions share the last saved viewport of this drawing. The undo timeline records changes to content, so there is no separate historical camera position. Exporting an earlier revision leaves the current drawing and redo chain intact.

### Change the ends of an arrow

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
| `reference` | `at`, `address` | Add a card with one line of CT address text |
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
| `crop` | `bounds` | Keep a rectangle in original image pixels. The frame changes and retained pixels stay in place |
| `pan_crop` | `origin` | Set the top-left source pixel `[x,y]` while keeping the frame in place |
| `reset_crop` | | Extend the current frame to show the entire source at the current scale |
| `flip_image` | `axis` | Reflect one selected image horizontally (`horizontal`) or vertically (`vertical`) |
| `set_point` | `index`, `at`, optional `bind` | Move one path vertex by zero-based index |
| `insert_point` | `index`, `at` | Bend a line or arrow by inserting a new point immediately before an existing noninitial point |
| `remove_point` | `index` | Remove one interior vertex. Existing endpoints and attachments stay in place |
| `set_text` | `text` | Change selected independent text, JSON Canvas text, group heading or edge caption. An empty caption removes it |
| `style` | Optional `stroke`, `fill`, `weight`, `pattern`, `rounded`, `opacity` | Set hex colors, stroke width, stroke pattern, rounding or opacity as a whole percent from 0 to 100 |
| `paste_style` | `style` from `copy-style` | Apply paint to the selection without copying an element |
| `arrowhead` | `at` (`start` or `end`), `shape` | Change just one end of the selected arrows. Use JSON `null` for a plain endpoint |
| `delete` | — | Remove the selection from the visible scene |
| `view` | `viewport` with `center`, `zoom`, `size` | Set the visible area and last-open preview without a new revision |
| `reveal` | `id` of a live element | Bring a label, caption or element into the viewport |
| `fit` | Optional `selection`, `zoom_in` | Frame all or selected elements |

### Reference cards

Right-click an editable reference card or select it and press **Enter** to inspect its **Location**. You can change its **Title**, **Subtitle**, **Icon** and **Location** together. The **Link** tool offers the same fields for new cards. Leave the title empty or choose **Automatic** for the icon to use the destination defaults. Double-click a recognized card to navigate.

Dropping a subscription saves its current display name and puts its ID underneath. If the source tab has no name available or demo mode is active, the title is **Azure subscription**. Opening the drawing does not query Azure or refresh saved names. Review the saved text before sharing a drawing.

The `set_card` action replaces the selected reference's presentation, stored in `customData.ctCard`. For example, `{"op":"set_card","presentation":{"title":"Development","subtitle":"Shared services","icon":null}}` keeps the existing address. Use a key from `ct excalidraw icons` for a custom icon. Use `set_reference` to change the address.

On **My User**, drag **Open user by object ID** to create a card for that specific directory object. Dragging the **My User** tab itself creates a link to whoever is signed in when the card opens.

A resource group card shows its icon and name. Drop a supported Azure resource, Entra object or navigation page to create a link. The card opens the overview using the current account. Use the context menu on **Open resource** to open a new tab or split. Unrecognized addresses stay editable as text. CT never runs an address in a drawing. The reference dialog trims surrounding horizontal spaces and preserves spaces inside the address. Pasting multiple lines keeps them visible for correction. The CLI requires the exact single-line address without surrounding whitespace.

CT saves the full text in an ordinary Excalidraw text element with `customData.ctReference`. The editor and static exports shorten long addresses to fit their cards. Narrow, short or rotated elements may display as text. If another editor changes the wording independently of the stored address, CT disables reference editing to preserve both.

A JSON Canvas export of a CT reference uses a standard text node with its complete address and the optional boolean field `ctResourceReference`. The first conversion from Excalidraw needs `--allow-lossy`. A tool that removes the field leaves readable text. CT never infers a reference from the text alone.

## Move a selection between drawings

Select elements, then press **Ctrl+C** to copy or **Ctrl+X** to cut. In the destination drawing, move the pointer to the desired center and press **Ctrl+V**. CT uses the Excalidraw clipboard JSON format. Ordinary text pastes as text. Pasted IDs are new. Labels, images and connections within the selection travel with it. External arrow endpoints detach. Include both endpoint nodes when copying a JSON Canvas edge. CT fits overflowing pasted labels where possible. When fitting could move a locked or fixed connector or its locked label, CT keeps the sender’s box and text layout. Such a label may still extend outside its box.

Use **Shift+Alt+C** to share visible pixels without editable data. This leaves the revision unchanged. A clipboard image requires a single pixel buffer. For a very large drawing use PNG export to a file instead. Run `ct excalidraw export $id ./selection.png --selection` for selected pixels or omit `--selection` for the whole drawing.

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
ct excalidraw export $id ./selection.png --selection
ct excalidraw export $id ./diagram.svg --embed-scene
```

Paste a screenshot with `Ctrl+V` over the editor or choose **More → Paste image**. The image appears as a preview while CT saves its pixels. You can pan, zoom or queue more images while it works. Finish saving before changing a shape. Undo follows the order in which you pasted. If your clipboard contains both text and an image, choose **More → Paste image** for the picture. CT can encode three images and capture one more at the same time. If Windows reports that the clipboard changed during capture, copy the intended image and paste it again. When the Windows change counter is unavailable, keep the clipboard unchanged until the preview appears.

When opening an image-heavy drawing, the editor footer counts how many images in the current view have appeared. A repeated image counts once for each visible placement. A preview stays visible as finer detail loads. The image issues menu lists any failures and lets you retry them.

The first open after a preview format update may rebuild reduced images from the originals. CT keeps older previews separate. A detected read error or damaged preview triggers a fallback to verified original pixels. Zooming beyond the original resolution reuses the available pixels.

Large clipboard images with up to 256 distinct colors can use a lossless PNG palette. Transparency is part of the color, including RGB values under fully transparent pixels. If a new color exceeds the palette, CT keeps all four channels for every pixel. Dropped and imported files keep their exact original bytes.

`image` accepts PNG, JPEG (including JFIF), GIF, WebP, BMP and ICO. CT checks the file contents before inserting the image. Animated images display and flatten to a still. The editable Excalidraw export, embedded scene and JSON Canvas asset folder retain the original bytes, including animation. AVIF and arbitrary SVG file insertion are unsupported. You can still use SVG icons and import SVG drawings with embedded scenes.

`images` checks the original sources for a drawing. It returns the element IDs that use each source, its format and size or the reason it could not be read. Add `--current-view` to check the saved viewport, `--revision N` to check an earlier version, or both. This can take longer than loading a thumbnail. The check reads each distinct original once and leaves the preview cache unchanged.

Press **Alt+Q** to search registry and navigation icons by name, area or key. Click **Icon**, **Name** or **Area** to sort, and drag a header divider to resize a column. Click a row or use the arrow keys and **Enter** to insert the original SVG or PNG.

Use `icons` for fuzzy search and pass the exact returned key to `icon`. Image and icon widths must be positive and finite, in world units. The optional `--x` and `--y` coordinates can be negative. Each omitted coordinate defaults to that axis of the saved viewport center. The original image remains available for portable export. CT icons retain their original artwork and separate terms. See [Azure](../crates/iconography_azure/ASSETS.md) and [Azure DevOps](../crates/iconography_azure_devops/ASSETS.md) provenance.

If an image fails to load, open the **image issues** menu at the bottom of Editor. **Preview only** means CT could show a reduced image while the original failed to load. The menu identifies each affected element and explains the problem. After correcting the source, choose **Retry visible images**. A preview cannot replace a missing original during export.

### Crop a screenshot

Source pixels are measured from the original image's top left, before any flip. `ct excalidraw images $id` reports the original size. Select one embedded raster image. For a 3840 × 2160 screenshot, this example keeps the center 1920 × 1080 pixels, slides the source under that frame 100 pixels to the left and flips the result.

```powershell
ct excalidraw edit $id --actions '[
  {"op":"crop","bounds":{"x":960,"y":540,"width":1920,"height":1080}},
  {"op":"pan_crop","origin":[1060,540]},
  {"op":"flip_image","axis":"horizontal"}
]'
ct excalidraw edit $id --actions '[{"op":"reset_crop"}]'
```

The three actions in the first command make one undo step. Resetting the crop keeps the flip and the new placement. A crop must fit within the source. CT can flip vector icons but only crops raster images. Cropping keeps all of the source in history and editable exports. To share only visible pixels, export a PNG with scene embedding turned off.

### Export an image

For PNG and SVG, choose **All**, **View** or **Selection**. Window routes accept `/all`, `/view` or `/selection` after `export/png` or `export/svg`. Selection includes attached labels and skips unselected layers, even where they overlap. Changing only the image format keeps the current area. Append `/all` to include the entire drawing. In the CLI use `--selection` with a saved selection in the current revision. You cannot combine it with `--current-view` or `--embed-scene`. A missing selection stops the export.

CLI image exports draw the complete scene by default. Use `--current-view` for the saved viewport and `--scale` for the output size. PNG produces visible pixels. CT renders it in strips, reusing image readers and processed pixels within a shared 64 MiB allowance. Images too large to retain can take longer to export. SVG clipping can leave an entire source image inside the file. Both approximate hand-drawn strokes, fonts, complex SVGs and bindings.

When text needs a glyph outside the bundled fonts, CT checks known local fonts in the background. On Windows it checks known names in the system Fonts directory. CT checks the target at each file link. It skips cycles, explicit network or device targets and files marked for remote recall. Windows still controls mapped drives and linked parent directories. Many systems supply a font with Han, kana and additional symbols. CT reserves one em of width for each unbundled character, so a font finishing its load cannot change the stored geometry. The font stays on your machine. Appearance can vary by system, especially for combined emoji and scripts that need shaping. A PNG export reports the first unavailable character by Unicode code point and draws a question mark. **Copy as PNG** leaves the clipboard untouched if a character would be replaced. SVG and editable scenes retain the text.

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

See the [implementation plan](plans/native-canvas.md) for current limitations and the [verification record](plans/native-canvas-verification.md) for test evidence.
