# Exercise the real Figue command tree with an isolated profile and synthetic data.
[CmdletBinding()]
param(
    [string] $Executable = (Join-Path $PSScriptRoot '../target/debug/cloud_terrastodon.exe'),
    [string] $FixtureRoot = (Join-Path ([IO.Path]::GetTempPath()) ("ct-canvas-" + [guid]::NewGuid()))
)
$ErrorActionPreference = 'Stop'
$Executable = (Resolve-Path -LiteralPath $Executable).Path
$previousProfile = $env:CLOUD_TERRASTODON_PROFILE
$previousMods = $env:CTMP_HOME
if (Test-Path -LiteralPath $FixtureRoot) { throw "Use a fresh fixture directory." }
$root = (New-Item -ItemType Directory -Path $FixtureRoot).FullName
$env:CLOUD_TERRASTODON_PROFILE = Join-Path $root 'profile'
$env:CTMP_HOME = Join-Path $root 'mods'
function Invoke-CanvasFixture {
    $response = & $Executable --output-format json excalidraw @args
    if ($LASTEXITCODE -ne 0) { throw "Canvas command failed ($LASTEXITCODE) $args" }
    $response | ConvertFrom-Json
}
try {
    $iconHelp = @(Invoke-CanvasFixture shortcuts 'icon CT')
    $spacingHelp = @(Invoke-CanvasFixture shortcuts 'distribute')
    $drawingHelp = @(Invoke-CanvasFixture shortcuts 'tools draw 7')
    $zoomHelp = @(Invoke-CanvasFixture shortcuts 'zoom -')
    $zenHelp = @(Invoke-CanvasFixture shortcuts 'zen mode')
    if ($zenHelp.Count -ne 1 -or $zenHelp[0].section -cne 'View' -or $zenHelp[0].keys -notmatch '^(Alt|Option)\+Z$') {
        throw 'Zen mode must appear in View with its platform shortcut.'
    }
    $keyHelp = @(Invoke-CanvasFixture shortcuts '?')
    if ($zoomHelp.Count -ne 1 -or $zoomHelp[0].section -cne 'View' -or $zoomHelp[0].action -cne 'Zoom in or out' -or
            $keyHelp.Count -ne 1 -or $keyHelp[0].keys -cne '?') {
        throw 'Search must find the keyboard minus and the help key'
    }
    if ($iconHelp.Count -ne 1 -or $iconHelp[0].action -cne 'Insert CT icon' -or
            $iconHelp[0].keys -notmatch '^(Alt|Option)\+Q$' -or $spacingHelp.Count -ne 2 -or
            $drawingHelp.Count -ne 1 -or $drawingHelp[0].keys -cne 'P / X / 7') {
        throw 'The keyboard guide must find actual tool aliases, icon insertion and both spacing commands'
    }
    $styleHelp = @(Invoke-CanvasFixture shortcuts 'style')
    if ($styleHelp.Count -ne 2 -or !($styleHelp.action -ceq 'Copy style') -or !($styleHelp.action -ceq 'Paste style')) {
        throw 'The shortcut reference must include both paint commands'
    }
    $flipHelp = @(Invoke-CanvasFixture shortcuts 'flip image')
    if ($flipHelp.Count -ne 2 -or !($flipHelp.keys -match '^Shift\+H$') -or !($flipHelp.keys -match '^Shift\+V$')) {
        throw 'Expected both image reflection shortcuts'
    }
    $branchHelp = @(Invoke-CanvasFixture shortcuts branch)
    if ($branchHelp.Count -ne 2 -or !($branchHelp.keys -match '\+Arrow$') -or !($branchHelp.keys -match 'repeat')) {
        throw 'Branching should explain both a single child and multiple siblings'
    }
    # Invalid explicit titles fail before publication or even looking up a source.
    foreach ($command in 'new', 'copy', 'rename') {
        $arguments = @($command)
        if ($command -ne 'new') { $arguments += [guid]::NewGuid().ToString() }
        $arguments += '   '
        $failure = & $Executable --output-format json excalidraw @arguments 2>&1 | Out-String
        if ($LASTEXITCODE -eq 0 -or !$failure.Contains('Give the canvas a name')) {
            throw "Expected title validation for $command. $failure"
        }
    }
    if ((Invoke-CanvasFixture list).documents.Count) { throw 'A blank name created a drawing' }
    $canvas = Invoke-CanvasFixture new '  Request flow  '
    $id = $canvas.id
    if (!$id -or $canvas.title -cne 'Request flow') { throw "New did not return an ID and normalized name" }
    $actions = @'
[
  {"op":"shape","kind":"rectangle","bounds":{"x":-360,"y":-40,"width":200,"height":80}},
  {"op":"style","stroke":"#364fc7","fill":"#edf2ff"},
  {"op":"label","text":"New request"},
  {"op":"shape","kind":"rectangle","bounds":{"x":5,"y":-40,"width":190,"height":80}},
  {"op":"style","fill":"#d3f9d8","stroke":"#2b8a3e"},
  {"op":"label","text":"Review"},
  {"op":"path","kind":"arrow","points":[[-150,0],[-72,-50],[-5,0]],"curved":true,"bind":true},
  {"op":"arrowhead","at":"start","shape":"circle_outline"},
  {"op":"arrowhead","at":"end","shape":"triangle"},
  {"op":"select","ids":[]},
  {"op":"fit"}
]
'@
    $edited = Invoke-CanvasFixture edit $id --actions $actions
    if ($edited.elements -ne 5 -or $edited.revision.number -ne 1) {throw "Unexpected batch result"}
    $inspection = Invoke-CanvasFixture show $id
    $arrow = $inspection.drawing.elements[4]
    if ($arrow.start_arrowhead -ne 'circle_outline' -or $arrow.end_arrowhead -ne 'triangle') {throw 'Missing endpoint markers'}
    if ($arrow.points.Count -ne 3 -or $arrow.bindings[0].mode -ne 'orbit' -or $arrow.bindings[1].elementId -ne $inspection.drawing.elements[2].id) {
        throw "Missing connected curve"
    }
    $renamed = Invoke-CanvasFixture rename $id '  Revised flow  '
    if ($renamed.id -ne $id -or $renamed.title -ne 'Revised flow' -or
            $renamed.revision.number -ne $edited.revision.number -or
            $renamed.viewport.zoom -ne $edited.viewport.zoom -or
            ($renamed.selection -join ',') -ne ($edited.selection -join ',')) {
        throw 'Rename changed the address, history or view'
    }
    $null = Invoke-CanvasFixture undo $id
    $undone = (Invoke-CanvasFixture show $id).summary
    if ($undone.elements -ne 0 -or $undone.title -ne 'Revised flow') {throw 'Undo after rename failed'}
    $old = Invoke-CanvasFixture show $id --revision 1
    if ($old.summary.elements -ne 5 -or $old.summary.revision.number -ne 1) {throw "Historical inspection failed"}
    $hits = @(Invoke-CanvasFixture find $id 'NEW request' --revision 1)
    if ($hits.Count -ne 1 -or $hits[0].text -cne 'New request' -or $hits[0].occurrences -ne 1 -or
            $hits[0].id -ne $inspection.drawing.elements[1].id -or @(Invoke-CanvasFixture find $id 'new request').Count) {
        throw 'Search did not distinguish the previous label from the current empty revision'
    }
    $fork = Invoke-CanvasFixture copy $id '  Independent copy  ' --revision 1
    if ($fork.id -eq $id -or $fork.title -cne 'Independent copy' -or
            $fork.elements -ne 5 -or $fork.revision.number -ne 0) {
        throw "Independent drawing copy failed"
    }
    $locate = ConvertTo-Json -Depth 6 -Compress -InputObject @(
        @{op='view'; viewport=@{center=@(12000,6000);zoom=0.05;size=@(820,520)}}
        @{op='reveal'; id=$hits[0].id}
    )
    $located = Invoke-CanvasFixture edit $fork.id --actions $locate
    $bounds = $hits[0].bounds
    if ($located.revision.number -ne 0 -or $located.selection.Count -or $located.viewport.zoom -ne 1 -or
            [Math]::Abs($located.viewport.center[0] - ($bounds.x + $bounds.width / 2)) -gt 1e-6 -or
            [Math]::Abs($located.viewport.center[1] - ($bounds.y + $bounds.height / 2)) -gt 1e-6) {
        throw 'Reveal should move the camera to the label without editing the copy'
    }
    $move = ConvertTo-Json -Depth 6 -Compress -InputObject @(
        @{op='select'; ids=@($inspection.drawing.elements[2].id)}
        @{op='move'; delta=@(40,20)}
    )
    $null = Invoke-CanvasFixture edit $fork.id --actions $move
    $moved = (Invoke-CanvasFixture show $fork.id).drawing.elements[4]
    if ($moved.points[2][0] -ne 39 -or $moved.points[2][1] -ne 20 -or $moved.points[1][1] -ne -50) {throw "Connector did not follow its target"}
    $label = ConvertTo-Json -Depth 6 -Compress -InputObject @(
        @{op='select'; ids=@($arrow.id)}
        @{op='label'; text='Ready?'}
    )
    $null = Invoke-CanvasFixture edit $fork.id --actions $label
    $withLabel = Invoke-CanvasFixture show $fork.id
    $labeled = $withLabel.drawing.elements
    if ($labeled.Count -ne 6 -or $labeled[5].text -ne 'Ready?' -or $labeled[3].bounds.x -ne ($inspection.drawing.elements[3].bounds.x + 40)) {
        throw "Label failed to follow the shape or attach to the connector"
    }
    # Reading a bound label should sample its owner without selecting it.
    # Leave the arrow selected for the following bend edit.
    $ownerStyle = & $Executable --output-format json excalidraw copy-style $fork.id --element $labeled[0].id | Out-String
    if ($LASTEXITCODE -or !$ownerStyle.Trim().StartsWith('[')) {throw 'Expected shape paint'}
    $labelStyle = & $Executable --output-format json excalidraw copy-style $fork.id --element $labeled[1].id | Out-String
    if ($LASTEXITCODE -or $labelStyle.Trim() -cne $ownerStyle.Trim()) {throw 'A bound label should select the paint of its owner'}
    $missing = & $Executable --output-format json excalidraw copy-style $fork.id --element missing-shape 2>&1 | Out-String
    if (!$LASTEXITCODE -or $missing -notmatch 'Missing element missing-shape') {
        throw "A missing style source must identify the unknown ID. $missing"
    }
    $unchanged = (Invoke-CanvasFixture show $fork.id).summary
    if ($unchanged.revision.number -ne $withLabel.summary.revision.number -or
            $unchanged.selection.Count -ne 1 -or $unchanged.selection[0] -ne $arrow.id) {
        throw 'Reading paint changed the current revision or selection'
    }
    $null = Invoke-CanvasFixture edit $fork.id --actions '[{"op":"insert_point","index":2,"at":[-12,-130]}]'
    $bent = (Invoke-CanvasFixture show $fork.id).drawing.elements
    if ($bent[4].points.Count -ne 4 -or $bent[4].points[2][1] -ne -130 -or
            $bent[4].bindings[1].elementId -ne $arrow.bindings[1].elementId -or
            $bent[5].id -ne $labeled[5].id -or $bent[5].bounds.y -eq $labeled[5].bounds.y) {
        throw 'Inserting a bend must keep the binding and move the existing label'
    }
    $null = Invoke-CanvasFixture edit $fork.id --actions '[{"op":"remove_point","index":2}]'
    $restored = (Invoke-CanvasFixture show $fork.id).drawing.elements
    if ($restored[4].points.Count -ne 3 -or $restored[4].points[2][0] -ne 39 -or
            $restored[5].bounds.y -ne $labeled[5].bounds.y) {
        throw 'Removing a bend did not restore the curve and attached label'
    }
    $beforeStyle = (Invoke-CanvasFixture show $fork.id).summary.revision.number
    $failure = & $Executable --output-format json excalidraw edit $fork.id --actions '[{"op":"layer","direction":"back"},{"op":"style","opacity":101}]' 2>&1 | Out-String
    if ($LASTEXITCODE -eq 0 -or !$failure.Contains('Expected an array of canvas actions') -or
            !$failure.Contains('Opacity must be between 0 and 100 percent') -or
            (Invoke-CanvasFixture show $fork.id).summary.revision.number -ne $beforeStyle) {
        throw "Out-of-range opacity must reject the entire batch before editing. $failure"
    }
    $null = Invoke-CanvasFixture edit $fork.id --actions '[{"op":"layer","direction":"back"},{"op":"style","opacity":43}]'
    $behind = (Invoke-CanvasFixture show $fork.id).drawing.elements
    if ($behind[0].id -ne $arrow.id -or $behind[1].id -ne $restored[5].id -or
            $behind[0].opacity -ne 0.43 -or $behind[1].opacity -ne 0.43 -or
            $behind[0].bindings[1].elementId -ne $arrow.bindings[1].elementId) {
        throw 'Lowering the arrow broke its label or connection'
    }
    $null = Invoke-CanvasFixture undo $fork.id
    $reverted = (Invoke-CanvasFixture show $fork.id).drawing.elements
    if ($reverted[4].id -ne $arrow.id -or $reverted[5].id -ne $restored[5].id -or
            $reverted[4].opacity -ne 1 -or $reverted[5].opacity -ne 1) {
        throw 'Undo did not restore the original paint order'
    }
    $converted = Join-Path $root 'flow.canvas'
    $null = Invoke-CanvasFixture export $fork.id $converted --allow-lossy
    $flow = Get-Content -LiteralPath $converted -Raw | ConvertFrom-Json
    if ($flow.nodes.Count -ne 2 -or $flow.edges[0].label -ne 'Ready?' -or $flow.nodes[0].label -ne 'New request') {throw "JSON Canvas labels failed"}
    $null = Invoke-CanvasFixture edit $fork.id --actions '[{"op":"unbind_label"}]'
    if ((Invoke-CanvasFixture show $fork.id).drawing.elements[5].label) {throw "Unbind left a text attachment"}
    $null = Invoke-CanvasFixture undo $fork.id
    if (!(Invoke-CanvasFixture show $fork.id).drawing.elements[5].label) {throw "Undo did not reattach the label"}
    $copy = Join-Path $root 'revision-one.excalidraw'
    $receipt = Invoke-CanvasFixture export $id $copy --revision 1
    if ($receipt.revision -ne 1 -or (Invoke-CanvasFixture import $copy).elements -ne 5) {throw "Historical export failed"}
    $portable = Get-Content -LiteralPath $copy -Raw | ConvertFrom-Json
    if ($portable.elements[4].startArrowhead -ne 'circle_outline' -or $portable.elements[4].endArrowhead -ne 'triangle') {
        throw 'Historical export changed arrowheads'
    }
    if ($portable.elements[0].boundElements.id -notcontains $arrow.id -or $portable.elements[1].containerId -ne $portable.elements[0].id -or $portable.elements[4].endBinding.fixedPoint[0] -ne 0) {
        throw "Portable arrow binding failed"
    }
    if ((Invoke-CanvasFixture show $id).summary.elements -ne 0) {throw "Historical read changed the head"}
    $null = Invoke-CanvasFixture redo $id
    if (@(Invoke-CanvasFixture history $id).Count -ne 4) {throw "Unexpected history"}
    $hits = @(Invoke-CanvasFixture icons 'strg acct')
    if ($hits[0].name -ne 'Storage account') {throw "Fuzzy icon search failed"}
    # A rejected placement must not write an original, a preview or a revision.
    $source = Join-Path $PSScriptRoot '../crates/excalidraw/tests/fixtures/excalidraw/smiley.png'
    $invalid = Join-Path $root 'invalid-position.json'
    $uri = 'data:image/png;base64,' + [Convert]::ToBase64String([IO.File]::ReadAllBytes($source))
    @{
        type = 'excalidraw/clipboard'
        elements = @(@{id='image'; type='image'; fileId='file'; x=0; y=0; width=100; height=100})
        files = @{file=@{id='file'; mimeType='image/png'; dataURL=$uri; created=1}}
    } | ConvertTo-Json -Depth 7 -Compress | Set-Content -LiteralPath $invalid -Encoding utf8
    $assets = Join-Path $env:CLOUD_TERRASTODON_PROFILE 'config/canvases/assets'
    $head = (Invoke-CanvasFixture show $id).summary.revision.number
    # Bad arguments must fail even when the target drawing cannot be opened.
    foreach ($target in @($id, [guid]::NewGuid().ToString())) {
        foreach ($case in @(
            @{Arguments=@('paste-elements', $target, $invalid, '--x', 'NaN'); Expected='coordinates must be finite'},
            @{Arguments=@('image', $target, $source, '--width', '0'); Expected='positive image width'},
            @{Arguments=@('icon', $target, $hits[0].key, '--width', '0'); Expected='positive image width'},
            @{Arguments=@('image', $target, $source, '--y', 'inf'); Expected='coordinates must be finite'},
            @{Arguments=@('icon', $target, 'MissingSyntheticIcon'); Expected='Unknown canvas icon MissingSyntheticIcon'}
        )) {
            $placement = $case.Arguments
            $failure = & $Executable --output-format json excalidraw @placement 2>&1 | Out-String
            if ($LASTEXITCODE -eq 0 -or !$failure.Contains($case.Expected)) {
                throw "Expected '$($case.Expected)' for $($placement[0]). $failure"
            }
            if ((Test-Path -LiteralPath $assets) -and @(Get-ChildItem -LiteralPath $assets -File -Recurse).Count) {
                throw "Rejected $($placement[0]) wrote image data"
            }
        }
    }
    if ((Invoke-CanvasFixture show $id).summary.revision.number -ne $head) {throw 'Invalid placement advanced the revision'}
    $null = Invoke-CanvasFixture icon $id $hits[0].key --x 285 --y 0 --width 84
    $image = Invoke-CanvasFixture image $id $source --x 400 --y 0 --width 64
    if ($image.elements -ne 7) {throw "Image or vector insertion failed"}
    $null = Invoke-CanvasFixture edit $id --actions '[{"op":"select","ids":[]},{"op":"fit"}]'
    $check = @(Invoke-CanvasFixture images $id --current-view)
    if ($check.Count -ne 2 -or $check[0].status.kind -ne 'vector' -or $check[1].status.mime -ne 'image/png') { throw 'Original image check failed' }
    if (@(Invoke-CanvasFixture images $id --revision 1).Count) { throw 'A previous revision must not report newer images' }
    $w, $h = $check[1].status.size
    $crop = ConvertTo-Json -InputObject @(
        @{op='select'; ids=@($image.selection[0])}
        @{op='crop'; bounds=@{x=$w/8; y=$h/8; width=$w/2; height=$h/2}}
        @{op='pan_crop'; origin=@(($w/4),($h/4))}
        @{op='flip_image'; axis='horizontal'}
    ) -Depth 5 -Compress
    $cropped = Invoke-CanvasFixture edit $id --actions $crop
    $detail = (Invoke-CanvasFixture show $id).drawing.elements[6]
    if ($cropped.revision.number -ne $image.revision.number+1 -or $detail.bounds.width -ne 32 -or
            $detail.uv[0][0] -ne 0.75 -or $detail.uv[0][1] -ne 0.25 -or
            $detail.uv[1][0] -ne 0.25 -or $detail.uv[1][1] -ne 0.75) {throw 'Image crop used display pixels or an incorrect mirror'}
    $null = & $Executable --output-format json excalidraw edit $id --actions '[{"op":"flip_image","axis":"vertical"},{"op":"pan_crop","origin":[-1,0]}]' 2>$null
    if ($LASTEXITCODE -eq 0 -or (Invoke-CanvasFixture show $id).summary.revision.number -ne $cropped.revision.number) {
        throw 'An invalid crop should reject the entire command'
    }
    $null = Invoke-CanvasFixture edit $id --actions '[{"op":"reset_crop"}]'
    $whole = (Invoke-CanvasFixture show $id).drawing.elements[6]
    if ($whole.bounds.width -ne 64 -or $whole.uv[0][0] -ne 1 -or $whole.uv[1][0] -ne 0) {throw 'Reset crop lost the reflection'}
    $null = Invoke-CanvasFixture undo $id
    $null = Invoke-CanvasFixture edit $id --actions '[{"op":"select","ids":[]},{"op":"fit"}]'
    $out = Join-Path $root 'request.excalidraw'
    $null = Invoke-CanvasFixture export $id $out
    if ((Invoke-CanvasFixture import $out).elements -ne 7) {throw "Drawing round trip failed"}
    foreach ($ext in 'svg','png') {
        $render = Join-Path $root "request.$ext"
        $null = Invoke-CanvasFixture export $id $render --scale 1.25 --current-view --embed-scene
        if ((Invoke-CanvasFixture import $render).elements -ne 7) {throw "Embedded $ext failed"}
    }
    $sourceHead = Invoke-CanvasFixture edit $id --actions '[{"op":"select_all"}]'
    $payload = Join-Path $root 'request.selection.json'
    $null = Invoke-CanvasFixture copy-elements $id $payload
    $bundle = Get-Content -LiteralPath $payload -Raw | ConvertFrom-Json
    if ($bundle.type -ne 'excalidraw/clipboard' -or $bundle.elements.Count -ne 7 -or @($bundle.files.PSObject.Properties).Count -ne 2) {
        throw "Expected only selected elements with their two original images"
    }
    if ((Invoke-CanvasFixture show $id).summary.revision.number -ne $sourceHead.revision.number) {throw "Copy changed the source"}
    # Exercise a wrapped, unpadded data URL on the actual clipboard-file
    # path. The second copy must contain the original bytes and MIME type.
    $pngBytes = [IO.File]::ReadAllBytes((Resolve-Path -LiteralPath $source).Path)
    $encoded = [Convert]::ToBase64String($pngBytes)
    $payloadText = Get-Content -LiteralPath $payload -Raw
    if (!$payloadText.Contains("data:image/png;base64,$encoded")) {throw "PNG bytes changed on copy"}
    $wrapped = [Convert]::ToBase64String($pngBytes,[Base64FormattingOptions]::InsertLineBreaks)
    $wrapped = $wrapped.TrimEnd('=').Replace("`r`n",'\n  ')
    $transport = Join-Path $root 'request.wrapped.json'
    Set-Content -LiteralPath $transport -Value $payloadText.Replace($encoded,$wrapped) -Encoding utf8NoBOM
    $pasted = Invoke-CanvasFixture paste-elements $fork.id $transport --x 600 --y 120
    $again = Join-Path $root 'round-trip.selection.json'
    $null = Invoke-CanvasFixture copy-elements $fork.id $again
    $roundTrip = Get-Content -LiteralPath $again -Raw | ConvertFrom-Json
    $png = @($roundTrip.files.PSObject.Properties.Value | Where-Object { $_.mimeType -eq 'image/png' })
    if ($png.Count -ne 1 -or $png[0].dataURL -cne "data:image/png;base64,$encoded") {
        throw "Wrapped PNG payload did not round-trip"
    }
    if ($pasted.elements -ne 13) {throw "Selection paste lost elements"}
    $together = (Invoke-CanvasFixture show $fork.id).drawing.elements
    if ($together[10].bindings[0].elementId -ne $together[6].id -or $together[10].bindings[1].elementId -ne $together[8].id) {
        throw "Pasted arrow attached to the original graph"
    }
    $cut = Invoke-CanvasFixture copy-elements $fork.id (Join-Path $root 'cut.json') --cut
    if ($cut.elements -ne 6 -or (Invoke-CanvasFixture undo $fork.id).elements -ne 13) {throw "Cut was not independently undoable"}
    $sample = Join-Path $PSScriptRoot '../crates/excalidraw/tests/fixtures/jsoncanvas/sample.canvas'
    $imported = Invoke-CanvasFixture import $sample
    $null = Invoke-CanvasFixture export $imported.id (Join-Path $root 'sample.canvas')
    $original = Get-Content -LiteralPath $sample -Raw | ConvertFrom-Json
    $editedSample = ConvertTo-Json -Depth 5 -Compress -InputObject @(
        @{op='select'; ids=@($original.nodes[0].id)}
        @{op='set_text'; text='Architecture'}
        @{op='select'; ids=@($original.edges[0].id)}
        @{op='set_text'; text='Read'}
    )
    $null = Invoke-CanvasFixture edit $imported.id --actions $editedSample
    $captions = Join-Path $root 'captions.canvas'
    $null = Invoke-CanvasFixture export $imported.id $captions
    $projection = Get-Content -LiteralPath $captions -Raw | ConvertFrom-Json
    if ($projection.nodes[0].label -ne 'Architecture' -or $projection.edges[0].label -ne 'Read' -or $projection.nodes[3].text -cne $original.nodes[3].text) {throw 'JSON Canvas captions or Markdown changed unexpectedly'}
    $null = Invoke-CanvasFixture undo $imported.id
    $reverted = Join-Path $root 'restored.canvas'
    $null = Invoke-CanvasFixture export $imported.id $reverted
    $prior = Get-Content -LiteralPath $reverted -Raw | ConvertFrom-Json
    if ($prior.nodes[0].label -ne $original.nodes[0].label -or $prior.edges[0].label) {throw 'JSON Canvas caption undo did not restore both labels'}
    $grouped = Invoke-CanvasFixture edit $imported.id --actions '[{"op":"select_all"},{"op":"group"}]'
    # Only the heading group covers this corner, outside the logo and Markdown nodes.
    $one = Invoke-CanvasFixture edit $imported.id --actions '[{"op":"select_area","bounds":{"x":-293,"y":-453,"width":4,"height":4},"individual":true}]'
    $area = Invoke-CanvasFixture edit $imported.id --actions '[{"op":"select_area","bounds":{"x":-293,"y":-453,"width":4,"height":4}}]'
    if ($one.selection.Count -ne 1 -or $one.selection[0] -cne $original.nodes[0].id -or
            $area.selection.Count -ne $grouped.elements -or $area.revision.number -ne $grouped.revision.number) {
        throw 'Area selection should respect individual and group modes without recording edits'
    }
    $choose = ConvertTo-Json -Depth 4 -Compress -InputObject @(
        @{op='select_groups'; ids=@($original.nodes[0].id)}
    )
    $chosenGroup = Invoke-CanvasFixture edit $imported.id --actions $choose
    if ($chosenGroup.selection.Count -ne $grouped.elements -or $chosenGroup.revision.number -ne $grouped.revision.number) {
        throw 'Selecting a group must include its members without editing the drawing'
    }
    $wouldLoseGroups = Join-Path $root 'needs-consent.canvas'
    $failure = & $Executable --output-format json excalidraw export $imported.id $wouldLoseGroups 2>&1 | Out-String
    if ($LASTEXITCODE -eq 0 -or !$failure.Contains('cannot retain Excalidraw groups') -or (Test-Path -LiteralPath $wouldLoseGroups)) {
        throw 'JSON Canvas export must report the lost grouping and wait for consent'
    }
    $null = Invoke-CanvasFixture edit $imported.id --actions '[{"op":"ungroup"}]'
    $null = Invoke-CanvasFixture undo $imported.id
    $members = (Invoke-CanvasFixture show $imported.id).drawing.elements
    if (@($members | Where-Object { $_.group_ids.Count -ne 1 }).Count -or
            @($members.group_ids | Sort-Object -Unique).Count -ne 1) {
        throw 'Undo did not restore the group'
    }
    $null = Invoke-CanvasFixture redo $imported.id
    $ungrouped = Join-Path $root 'ungrouped.canvas'
    $null = Invoke-CanvasFixture export $imported.id $ungrouped
    if ((Get-FileHash -LiteralPath $ungrouped).Hash -ne (Get-FileHash -LiteralPath $reverted).Hash) {
        throw 'Removing a group changed the JSON Canvas document'
    }
    $center = ConvertTo-Json -Depth 4 -Compress -InputObject @(
        @{op='select'; ids=@($original.nodes[0].id, $original.nodes[2].id)}
        @{op='align'; direction='horizontal_center'}
    )
    $aligned = Invoke-CanvasFixture edit $imported.id --actions $center
    $again = Invoke-CanvasFixture edit $imported.id --actions $center
    if ($again.revision.number -ne $aligned.revision.number) { throw 'Repeated alignment changed a half-pixel tie' }
    $alignedFile = Join-Path $root 'aligned.canvas'
    $null = Invoke-CanvasFixture export $imported.id $alignedFile
    $alignedDoc = Get-Content -LiteralPath $alignedFile -Raw | ConvertFrom-Json
    if ($alignedDoc.nodes[2].x -ne -104 -or $alignedDoc.nodes[2].y -ne $original.nodes[2].y -or
            $alignedDoc.edges[0].fromNode -cne $original.edges[0].fromNode) {
        throw 'Alignment changed the wrong axis or detached an edge'
    }
    $null = Invoke-CanvasFixture undo $imported.id
    if ((Invoke-CanvasFixture show $imported.id).drawing.elements[2].bounds.x -ne $original.nodes[2].x) {
        throw 'Alignment undo did not restore the original position'
    }
    $space = ConvertTo-Json -Depth 4 -Compress -InputObject @(
        @{op='select'; ids=@($original.nodes[0].id, $original.nodes[2].id, $original.nodes[3].id)}
        @{op='distribute'; direction='horizontal'}
    )
    $placed = Invoke-CanvasFixture edit $imported.id --actions $space
    $again = Invoke-CanvasFixture edit $imported.id --actions $space
    $placedFile = Join-Path $root 'spaced.canvas'
    $null = Invoke-CanvasFixture export $imported.id $placedFile
    $spaced = Get-Content -LiteralPath $placedFile -Raw | ConvertFrom-Json
    if ($placed.revision.number -ne $again.revision.number -or $spaced.nodes[0].x -ne -308 -or
            $spaced.nodes[0].y -ne $original.nodes[0].y -or $spaced.nodes[2].x -ne $original.nodes[2].x -or
            $spaced.nodes[3].x -ne $original.nodes[3].x -or $spaced.edges[0].toNode -cne $original.edges[0].toNode) {
        throw 'Distribution should space overlapping centers once and preserve the outer nodes'
    }
    $null = Invoke-CanvasFixture undo $imported.id
    $unspaced = Join-Path $root 'unspaced.canvas'
    $null = Invoke-CanvasFixture export $imported.id $unspaced
    if ((Get-FileHash -LiteralPath $unspaced).Hash -ne (Get-FileHash -LiteralPath $reverted).Hash) { throw 'Distribution undo lost JSON Canvas data' }
    $null = Invoke-CanvasFixture add-folder (Join-Path $PSScriptRoot '../crates/excalidraw/tests/fixtures')
    $results = Invoke-CanvasFixture discover
    if ($results.files.Count -ne 5) {throw "Expected four embedded scenes and one JSON Canvas"}
    $null = Invoke-CanvasFixture remove-folder (Join-Path $PSScriptRoot '../crates/excalidraw/tests/fixtures')
    if (@(Invoke-CanvasFixture folders).Count -ne 0) {throw "Root removal failed"}
    # This tree contains only synthetic drawings. An explicitly chosen junction
    # resolves once, and the nested junction must never expand discovery.
    if ($IsWindows) {
        $chosen = (New-Item -ItemType Directory -Path (Join-Path $root 'Chosen')).FullName
        $outside = (New-Item -ItemType Directory -Path (Join-Path $root 'Adjacent')).FullName
        Copy-Item -LiteralPath $copy -Destination (Join-Path $chosen 'visible.json')
        Copy-Item -LiteralPath $copy -Destination (Join-Path $outside 'outside.json')
        $null = New-Item -ItemType Junction -Path (Join-Path $chosen 'nested') -Target $outside
        $aliasPath = (New-Item -ItemType Junction -Path (Join-Path $root 'alias') -Target $chosen).FullName
        $null = Invoke-CanvasFixture add-folder $aliasPath
        $scoped = Invoke-CanvasFixture discover
        if ($scoped.errors.Count -or $scoped.files.Count -ne 1 -or !(($scoped.files[0].path).EndsWith('visible.json'))) {
            throw 'An explicit junction must discover only its target, without following nested links'
        }
        $null = Invoke-CanvasFixture remove-folder (Join-Path $root 'ALIAS')
        $local = (New-Item -ItemType Directory -Path (Join-Path $chosen 'subfolder')).FullName
        $null = Invoke-CanvasFixture add-folder (Join-Path $aliasPath 'subfolder')
        $pinned = @(Invoke-CanvasFixture folders)
        if ($pinned.Count -ne 1 -or $pinned[0] -ne $local) {
            throw 'A root inside a junction must retain the actual selected location'
        }
        $null = Invoke-CanvasFixture remove-folder $local
        if (@(Invoke-CanvasFixture folders).Count) {throw 'Case-variant root removal failed'}
    }
    if ($IsWindows) {
        Add-Type -AssemblyName System.Drawing
        $gif = Join-Path $root 'palette.gif'
        $sampleImage = [System.Drawing.Bitmap]::new(12, 8)
        try {
            $sampleImage.SetPixel(2, 3, [System.Drawing.Color]::CornflowerBlue)
            $sampleImage.Save($gif, [System.Drawing.Imaging.ImageFormat]::Gif)
        }
        finally {
            $sampleImage.Dispose()
        }
        $null = Invoke-CanvasFixture image $id $gif --x 14000
        $null = Invoke-CanvasFixture image $id $gif --x 14500
        $allSources = @(Invoke-CanvasFixture images $id)
        $gifCheck = $allSources[2]
        if ($allSources.Count -ne 3 -or $gifCheck.elements.Count -ne 2 -or $gifCheck.status.mime -ne 'image/gif' -or ($gifCheck.status.size -join 'x') -ne '12x8') {
            throw 'Two GIFs should share one verified original'
        }
        if (@(Invoke-CanvasFixture images $id --current-view).Count -ne 2) { throw 'The saved viewport should exclude the offscreen GIF' }
        $gifExport = Join-Path $root 'palette.excalidraw'
        $null = Invoke-CanvasFixture export $id $gifExport
        $gif64 = [Convert]::ToBase64String([IO.File]::ReadAllBytes($gif))
        if (!(Get-Content -LiteralPath $gifExport -Raw).Contains("data:image/gif;base64,$gif64")) {
            throw 'GIF bytes were not retained in the editable export'
        }
    }
    # Exchanging a drawing across directories keeps the actual PNG, SVG and
    # GIF originals. Neither discovery nor normal import opens any file node.
    $package = Join-Path $root 'transfer.canvas'
    $published = Invoke-CanvasFixture export $id $package --allow-lossy
    if (!$published.assets -or !(Test-Path -LiteralPath $published.assets -PathType Container)) {throw 'Missing companion folder'}
    $plain = Invoke-CanvasFixture import $package
    if (@(Invoke-CanvasFixture images $plain.id).Count) {throw 'A normal import should leave file nodes inert'}
    $withAssets = Invoke-CanvasFixture import $package --with-assets
    $expected = @(Invoke-CanvasFixture images $id)
    $restored = @(Invoke-CanvasFixture images $withAssets.id)
    if ($restored.Count -ne $expected.Count -or $restored.Count -lt 2) {throw 'Missing imported companion'}
    for ($i = 0; $i -lt $expected.Count; $i++) {
        if (!$expected[$i].digest -or $expected[$i].digest -cne $restored[$i].digest -or
            ($expected[$i].elements -join ',') -cne ($restored[$i].elements -join ',')) {
            throw 'Reopened image bytes or element IDs changed'
        }
    }
    $moved = Join-Path $root 'moved.canvas'
    $null = Invoke-CanvasFixture export $withAssets.id $moved
    $newPaths = Get-Content -LiteralPath $moved -Raw
    if (!$newPaths.Contains('moved.canvas.assets/') -or $newPaths.Contains('transfer.canvas.assets/')) {throw 'Companions did not move with the new export'}
    if ($IsWindows) {
        $redirected = Join-Path $root 'alias.canvas'
        $null = New-Item -ItemType Junction -Path "${redirected}.assets" -Target $published.assets
        $packageText = Get-Content -LiteralPath $package -Raw
        Set-Content -LiteralPath $redirected -Value $packageText.Replace('transfer.canvas.assets/', 'alias.canvas.assets/') -Encoding utf8NoBOM
        $rejection = & $Executable --output-format json excalidraw import $redirected --with-assets 2>&1 | Out-String
        if ($LASTEXITCODE -eq 0 -or $rejection -notmatch 'local companion folder|direct local directory|reparse point') {
            throw "Companion junction was not safely rejected. $rejection"
        }
    }
    $links = (Invoke-CanvasFixture new 'Resource references').id
    $null = Invoke-CanvasFixture edit $links --actions '[{"op":"reference","at":[0,0],"address":"ct excalidraw list"}]'
    $reference = (Invoke-CanvasFixture show $links).drawing.elements[0]
    if ($reference.card.kind -ne 'resource' -or $reference.reference -cne 'ct excalidraw list') {
        throw 'Missing CT reference card'
    }
    foreach ($bad in @(
        @{Action='[{"op":"set_reference","address":123}]'; Expected='A CT address must be a string'},
        @{Action='[{"op":"set_reference","address":"two\nlines"}]'; Expected='single-line CT address'}
    )) {
        $failure = & $Executable --output-format json excalidraw edit $links --actions $bad.Action 2>&1 | Out-String
        if ($LASTEXITCODE -eq 0 -or !$failure.Contains('Expected an array of canvas actions') -or !$failure.Contains($bad.Expected)) {
            throw "Expected '$($bad.Expected)' when rejecting a malformed address. $failure"
        }
    }
    $address = "ct excalidraw show $id --revision 1"
    $action = ConvertTo-Json -Depth 4 -Compress -InputObject @(@{op='set_reference'; address=$address})
    $revision = Invoke-CanvasFixture edit $links --actions $action
    if ($revision.revision.number -ne 2) {throw 'Rejected inputs created a revision'}
    $null = Invoke-CanvasFixture undo $links
    if ((Invoke-CanvasFixture show $links).drawing.elements[0].reference -cne 'ct excalidraw list') {
        throw 'Undo lost the old address'
    }
    $null = Invoke-CanvasFixture redo $links
    $card = Join-Path $root 'reference.canvas'
    $null = Invoke-CanvasFixture export $links $card --allow-lossy
    $node = (Get-Content -LiteralPath $card -Raw | ConvertFrom-Json).nodes[0]
    if ($node.type -ne 'text' -or $node.text -cne $address -or !$node.ctResourceReference) {
        throw 'The standard text node did not retain its address'
    }
    $roundTrip = (Invoke-CanvasFixture import $card).id
    $fromCard = (Invoke-CanvasFixture show $roundTrip).drawing.elements[0]
    if ($fromCard.card.kind -ne 'resource' -or $fromCard.reference -cne $address -or $fromCard.id -ne $reference.id) {
        throw 'The portable card lost its identity or address'
    }
    # Leave a redo branch and a selected card. Restore should clear both
    # but still be undoable when the next process opens this document.
    $pending = Invoke-CanvasFixture edit $links --actions '[{"op":"set_reference","address":"ct excalidraw folders"}]'
    $previous = Invoke-CanvasFixture undo $links
    if ($previous.selection.Count -ne 1 -or $previous.selection[0] -cne $reference.id -or
            $null -eq $previous.revision.redo -or $previous.revision.redo -ne $pending.revision.number) {
        throw "Expected the selected card and pending redo before restore. $($previous | ConvertTo-Json -Depth 4 -Compress)"
    }
    $returned = Invoke-CanvasFixture restore $links 1
    $reopened = Invoke-CanvasFixture show $links
    foreach ($state in $returned, $reopened.summary) {
        if ($state.selection -isnot [array] -or $state.selection.Count -ne 0 -or
                $null -ne $state.revision.redo) {
            throw "Restore must clear selection and redo. $($state | ConvertTo-Json -Depth 4 -Compress)"
        }
    }
    if ($returned.revision.number -ne ($previous.revision.number + 1) -or
            $returned.revision.undo -ne $previous.revision.number -or
            $returned.revision.scene -ne 1 -or
            $reopened.summary.revision.number -ne $returned.revision.number -or
            $reopened.drawing.elements[0].reference -cne $reference.reference) {
        $step = $returned.revision | ConvertTo-Json -Compress
        $saved = $reopened.drawing.elements[0].reference
        throw "Unexpected restore from r$($previous.revision.number). Got $step, reopened r$($reopened.summary.revision.number) with '$saved'"
    }
    $null = Invoke-CanvasFixture undo $links
    if ((Invoke-CanvasFixture show $links).drawing.elements[0].reference -cne $address) {
        throw 'Undo after restore lost the newer address'
    }
    $null = Invoke-CanvasFixture redo $links
    if ((Invoke-CanvasFixture show $links).drawing.elements[0].reference -cne $reference.reference) {
        throw 'Redo after restore did not return to the chosen address'
    }
    # Use a separate document to test branch selection, history and the
    # portable arrow bindings. Multi-child creation is one edit.
    $tree = (Invoke-CanvasFixture new 'Triage flow').id
    $parent = Invoke-CanvasFixture edit $tree --actions '[{"op":"shape","kind":"rectangle","bounds":{"x":0,"y":0,"width":160,"height":64}}]'
    $row = Invoke-CanvasFixture edit $tree --actions '[{"op":"branch","direction":"down","count":3}]'
    $treeItems = (Invoke-CanvasFixture show $tree).drawing.elements
    if ($row.elements -ne 7 -or $row.selection.Count -ne 1 -or $row.selection[0] -ne $treeItems[1].id -or
            $row.revision.number -ne $parent.revision.number+1 -or $treeItems[1].bounds.x -ne -260 -or
            @($treeItems | Where-Object { $_.kind -eq 'arrow' -and $_.bindings[0].elementId -eq $parent.selection[0] }).Count -ne 3) {
        throw 'Branching requires three linked siblings with the first child selected'
    }
    # The siblings and parent must stay out of the selected child's export.
    $childSvg = Join-Path $root 'one-child.svg'
    $treeSvg = Join-Path $root 'tree.svg'
    $null = Invoke-CanvasFixture export $tree $childSvg --selection
    $null = Invoke-CanvasFixture export $tree $treeSvg
    $oneChild = ([xml][IO.File]::ReadAllText($childSvg)).DocumentElement
    $allChildren = ([xml][IO.File]::ReadAllText($treeSvg)).DocumentElement
    if ([int]$oneChild.width -ge [int]$allChildren.width / 2 -or [int]$oneChild.height -ge [int]$allChildren.height) {
        throw 'Selection export included the rest of the branch'
    }
    $unsafePath = Join-Path $root 'forbidden.png'
    $failure = & $Executable --output-format json excalidraw export $tree $unsafePath --selection --embed-scene 2>&1 | Out-String
    if ($LASTEXITCODE -eq 0 -or !$failure.Contains('Selection export cannot') -or (Test-Path -LiteralPath $unsafePath)) {
        throw "Selection export must never include the complete scene. $failure"
    }
    $failure = & $Executable --output-format json excalidraw export $tree $unsafePath --selection --current-view 2>&1 | Out-String
    if ($LASTEXITCODE -eq 0 -or !$failure.Contains('Choose either --selection or --current-view') -or (Test-Path -LiteralPath $unsafePath)) {
        throw "Conflicting export extents must fail before a file is created. $failure"
    }
    $failure = & $Executable --output-format json excalidraw export $tree $unsafePath --revision 0 --selection 2>&1 | Out-String
    if ($LASTEXITCODE -eq 0 -or !$failure.Contains('Select elements in the current revision first') -or (Test-Path -LiteralPath $unsafePath)) {
        throw "A missing selection must not broaden an image export. $failure"
    }
    $treeFile = Join-Path $root 'tree.excalidraw'
    $null = Invoke-CanvasFixture export $tree $treeFile
    $treeData = (Get-Content -LiteralPath $treeFile -Raw | ConvertFrom-Json).elements
    foreach ($index in 2,4,6) {
        $link = $treeData[$index]
        $child = $treeData[$index-1]
        if ($link.startBinding.elementId -ne $parent.selection[0] -or $link.endBinding.elementId -ne $child.id -or
                $treeData[0].boundElements.id -notcontains $link.id -or $child.boundElements.id -notcontains $link.id) {
            throw 'The exported branch requires reciprocal bindings at both ends'
        }
    }
    if ((Invoke-CanvasFixture undo $tree).elements -ne 1 -or (Invoke-CanvasFixture redo $tree).elements -ne 7) {
        throw 'The entire branch must undo and redo together'
    }
    # Exercise the exact JSON pipe shown in docs/native-canvas.md. Take
    # paint from an older revision while a different selection is active.
    $sourceArrow = $treeItems[2].id
    $selectOne = ConvertTo-Json -InputObject @(@{op='select';ids=@($sourceArrow)}) -Compress
    $null = Invoke-CanvasFixture edit $tree --actions $selectOne
    $painted = Invoke-CanvasFixture edit $tree --actions '[{"op":"style","pattern":"dashed","stroke":"#195ac2","weight":4},{"op":"arrowhead","at":"start","shape":"circle_outline"}]'
    $sample = & $Executable --output-format json excalidraw copy-style $tree | Out-String
    if ($LASTEXITCODE -or !$sample.Trim().StartsWith('[')) {throw 'Expected a reusable paint batch'}
    $null = Invoke-CanvasFixture edit $tree --actions '[{"op":"style","pattern":"dotted"}]'
    $targets = @($treeItems[4].id,$treeItems[6].id)
    $selection = ConvertTo-Json -InputObject @(@{op='select';ids=$targets}) -Compress
    $base = Invoke-CanvasFixture edit $tree --actions $selection
    $empty = & $Executable --output-format json excalidraw copy-style $tree --revision $painted.revision.number 2>&1 | Out-String
    if (!$LASTEXITCODE -or $empty -notmatch '--element') {
        throw "A historic revision needs an explicit style source. $empty"
    }
    $prior = & $Executable --output-format json excalidraw copy-style $tree --element $sourceArrow --revision $painted.revision.number | Out-String
    if ($LASTEXITCODE -or $prior.Trim() -cne $sample.Trim()) {throw 'The earlier revision must supply the original paint'}
    $styled = Invoke-CanvasFixture edit $tree --actions $prior
    $again = Invoke-CanvasFixture edit $tree --actions $sample
    $paths = (Invoke-CanvasFixture show $tree).drawing.elements
    if ($styled.revision.number -ne $base.revision.number+1 -or $again.revision.number -ne $styled.revision.number -or
            $paths[2].stroke_style -cne 'dotted' -or $again.selection.Count -ne 2) {
        throw 'Paint transfer must apply once and leave the source alone'
    }
    foreach ($index in 4,6) {
        $path = $paths[$index]
        if ($path.stroke_style -cne 'dashed' -or $path.stroke -cne '#195ac2' -or $path.weight -ne 4 -or
                $path.start_arrowhead -cne 'circle_outline' -or $path.bindings[1].elementId -cne $treeItems[$index-1].id) {
            throw 'The destination must receive paint and keep its binding'
        }
    }
    $null = Invoke-CanvasFixture undo $tree
    $afterUndo = (Invoke-CanvasFixture show $tree).drawing.elements
    if ($afterUndo[2].stroke_style -cne 'dotted' -or $afterUndo[4].stroke_style -cne 'solid' -or $afterUndo[6].stroke_style -cne 'solid') {
        throw 'One undo must revert exactly the two destination styles'
    }
    $library = Invoke-CanvasFixture list
    if ($library.errors.Count -or $library.documents.Count -ne 12) {throw 'Unexpected drawing inventory'}
    $damagedId = [guid]::NewGuid()
    $damaged = Join-Path $env:CLOUD_TERRASTODON_PROFILE "config/canvases/documents/$damagedId"
    $null = New-Item -ItemType Directory -Path $damaged
    Set-Content -LiteralPath (Join-Path $damaged 'head.json') -Value '{'
    $partial = Invoke-CanvasFixture list
    if ($partial.documents.Count -ne 12 -or $partial.errors.Count -ne 1 -or !$partial.errors[0].Contains("$damagedId")) {
        throw 'A broken head should be reported separately from readable drawings'
    }
    $null = Invoke-CanvasFixture show $id
    [pscustomobject]@{Profile=$env:CLOUD_TERRASTODON_PROFILE; Root=$root; Canvas=$id; Documents=$library.documents.Count}
}
finally {
    $env:CLOUD_TERRASTODON_PROFILE = $previousProfile
    $env:CTMP_HOME = $previousMods
}
