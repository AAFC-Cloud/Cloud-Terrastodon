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
    $canvas = Invoke-CanvasFixture new 'Request flow'
    $id = $canvas.id
    if (!$id) { throw "New did not return a canvas ID" }
    $actions = @'
[
  {"op":"shape","kind":"rectangle","bounds":{"x":-360,"y":-40,"width":200,"height":80}},
  {"op":"style","stroke":"#364fc7","fill":"#edf2ff"},
  {"op":"text","at":[-325,-12],"text":"New request"},
  {"op":"shape","kind":"rectangle","bounds":{"x":5,"y":-40,"width":190,"height":80}},
  {"op":"style","fill":"#d3f9d8","stroke":"#2b8a3e"},
  {"op":"text","at":[61,-12],"text":"Review"},
  {"op":"path","kind":"arrow","points":[[-150,0],[-72,-50],[-5,0]],"curved":true,"bind":true},
  {"op":"select","ids":[]},
  {"op":"fit"}
]
'@
    $edited = Invoke-CanvasFixture edit $id --actions $actions
    if ($edited.elements -ne 5 -or $edited.revision.number -ne 1) {throw "Unexpected batch result"}
    $inspection = Invoke-CanvasFixture show $id
    $arrow = $inspection.drawing.elements[4]
    if ($arrow.points.Count -ne 3 -or $arrow.bindings[0].mode -ne 'orbit' -or $arrow.bindings[1].elementId -ne $inspection.drawing.elements[2].id) {
        throw "Missing connected curve"
    }
    $null = Invoke-CanvasFixture undo $id
    if ((Invoke-CanvasFixture show $id).summary.elements -ne 0) {throw "Undo failed"}
    $old = Invoke-CanvasFixture show $id --revision 1
    if ($old.summary.elements -ne 5 -or $old.summary.revision.number -ne 1) {throw "Historical inspection failed"}
    $fork = Invoke-CanvasFixture copy $id 'Independent copy' --revision 1
    if ($fork.id -eq $id -or $fork.elements -ne 5 -or $fork.revision.number -ne 0) {throw "Independent drawing copy failed"}
    $move = ConvertTo-Json -Depth 6 -Compress -InputObject @(
        @{op='select'; ids=@($inspection.drawing.elements[2].id)}
        @{op='move'; delta=@(40,20)}
    )
    $null = Invoke-CanvasFixture edit $fork.id --actions $move
    $moved = (Invoke-CanvasFixture show $fork.id).drawing.elements[4]
    if ($moved.points[2][0] -ne 39 -or $moved.points[2][1] -ne 20 -or $moved.points[1][1] -ne -50) {throw "Connector did not follow its target"}
    $copy = Join-Path $root 'revision-one.excalidraw'
    $receipt = Invoke-CanvasFixture export $id $copy --revision 1
    if ($receipt.revision -ne 1 -or (Invoke-CanvasFixture import $copy).elements -ne 5) {throw "Historical export failed"}
    $portable = Get-Content -LiteralPath $copy -Raw | ConvertFrom-Json
    if ($portable.elements[0].boundElements[0].id -ne $arrow.id -or $portable.elements[4].endBinding.fixedPoint[0] -ne 0) {
        throw "Portable arrow binding failed"
    }
    if ((Invoke-CanvasFixture show $id).summary.elements -ne 0) {throw "Historical read changed the head"}
    $null = Invoke-CanvasFixture redo $id
    if (@(Invoke-CanvasFixture history $id).Count -ne 4) {throw "Unexpected history"}
    $hits = @(Invoke-CanvasFixture icons 'strg acct')
    if ($hits[0].name -ne 'Storage account') {throw "Fuzzy icon search failed"}
    $null = Invoke-CanvasFixture icon $id $hits[0].key --x 285 --y 0 --width 84
    $source = Join-Path $PSScriptRoot '../crates/excalidraw/tests/fixtures/excalidraw/smiley.png'
    $image = Invoke-CanvasFixture image $id $source --x 400 --y 0 --width 64
    if ($image.elements -ne 7) {throw "Image or vector insertion failed"}
    $null = Invoke-CanvasFixture edit $id --actions '[{"op":"select","ids":[]},{"op":"fit"}]'
    $out = Join-Path $root 'request.excalidraw'
    $null = Invoke-CanvasFixture export $id $out
    if ((Invoke-CanvasFixture import $out).elements -ne 7) {throw "Drawing round trip failed"}
    foreach ($ext in 'svg','png') {
        $render = Join-Path $root "request.$ext"
        $null = Invoke-CanvasFixture export $id $render --scale 1.25 --current-view --embed-scene
        if ((Invoke-CanvasFixture import $render).elements -ne 7) {throw "Embedded $ext failed"}
    }
    $sample = Join-Path $PSScriptRoot '../crates/excalidraw/tests/fixtures/jsoncanvas/sample.canvas'
    $imported = Invoke-CanvasFixture import $sample
    $null = Invoke-CanvasFixture export $imported.id (Join-Path $root 'sample.canvas')
    $null = Invoke-CanvasFixture add-folder (Join-Path $PSScriptRoot '../crates/excalidraw/tests/fixtures')
    $results = Invoke-CanvasFixture discover
    if ($results.files.Count -ne 5) {throw "Expected four embedded scenes and one JSON Canvas"}
    $null = Invoke-CanvasFixture remove-folder (Join-Path $PSScriptRoot '../crates/excalidraw/tests/fixtures')
    if (@(Invoke-CanvasFixture folders).Count -ne 0) {throw "Root removal failed"}
    [pscustomobject]@{Profile=$env:CLOUD_TERRASTODON_PROFILE; Root=$root; Canvas=$id; Documents=@(Invoke-CanvasFixture list).Count}
}
finally {
    $env:CLOUD_TERRASTODON_PROFILE = $previousProfile
    $env:CTMP_HOME = $previousMods
}
