# Use CT's real window and semantic commands with synthetic drawings in a fresh profile.
# The app renders offscreen, without restoring a window or authenticating an account.
[CmdletBinding()]
param(
    [string] $Executable = (Join-Path $PSScriptRoot '../target/debug/cloud_terrastodon.exe'),
    [string] $FixtureRoot = (Join-Path ([IO.Path]::GetTempPath()) ("ct-canvas-review-" + [guid]::NewGuid())),
    [string[]] $Sizes = @('1280x800','900x610'),
    [switch] $ImageBenchmark,
    [switch] $FullColor,
    [switch] $Include256,
    [switch] $Include1024,
    [switch] $JsonCanvas,
    [switch] $References,
    [switch] $Bends,
    [switch] $Arrowheads,
    [switch] $Groups,
    [switch] $Flow,
    [switch] $Styles,
    [switch] $Crop
)
$ErrorActionPreference = 'Stop'
$Executable = (Resolve-Path -LiteralPath $Executable).Path
$previousProfile = $env:CLOUD_TERRASTODON_PROFILE
$previousMods = $env:CTMP_HOME
if (($Include256 -or $Include1024 -or $FullColor) -and !$ImageBenchmark) {throw 'Use -Include256, -Include1024 and -FullColor only with -ImageBenchmark.'}
if (@($ImageBenchmark, $JsonCanvas, $References, $Bends, $Arrowheads, $Groups, $Flow, $Styles, $Crop | Where-Object { $_ }).Count -gt 1) {
    throw 'Choose one review fixture.'
}
if (Test-Path -LiteralPath $FixtureRoot) {throw 'Choose a new fixture directory.'}
if (!$Sizes -or ($Sizes | Where-Object {$_ -notmatch '^[0-9]+x[0-9]+$'})) {throw 'Use WIDTHxHEIGHT sizes.'}
$root = (New-Item -ItemType Directory -Path $FixtureRoot).FullName
$env:CLOUD_TERRASTODON_PROFILE = Join-Path $root 'profile'
$env:CTMP_HOME = Join-Path $root 'mods'

function Invoke-ReviewCanvasCommand {
    $response = & $Executable --output-format json excalidraw @args
    if ($LASTEXITCODE -ne 0) {throw "Canvas command failed ($LASTEXITCODE) $args"}
    $response | ConvertFrom-Json
}

function Save-EditableCanvasExports([string]$Canvas, [string]$Name) {
    $portable = Join-Path $root "$Name.excalidraw"
    $null = Invoke-ReviewCanvasCommand export $Canvas $portable
    foreach ($extension in 'png','svg') {
        $path = Join-Path $root "$Name.$extension"
        $null = Invoke-ReviewCanvasCommand export $Canvas $path --embed-scene
        $reopened = Invoke-ReviewCanvasCommand import $path
        $roundtrip = Join-Path $root "$Name-$extension.excalidraw"
        $null = Invoke-ReviewCanvasCommand export $reopened.id $roundtrip
        if ((Get-FileHash -LiteralPath $roundtrip).Hash -ne (Get-FileHash -LiteralPath $portable).Hash) {
            throw "Reopening $Name.$extension changed the editable scene."
        }
    }
}

function Save-ReviewCanvasLayouts([string]$Size, [System.Collections.IDictionary]$Pages) {
    $log = Join-Path $root "$Size-egui.log"
    $stderr = Join-Path $root "$Size-egui.err"
    if (Test-Path -LiteralPath $log) {throw 'Choose distinct review sizes.'}
    $process = Start-Process -FilePath $Executable -ArgumentList @('egui','--auth-source','none','--background-size',$Size) -PassThru -WindowStyle Hidden -RedirectStandardOutput $log -RedirectStandardError $stderr
    try {
        # Wait for the specific window. Never send an untargeted window command.
        $deadline = [DateTime]::UtcNow.AddSeconds(35)
        $ready = $false
        do {
            Start-Sleep -Milliseconds 500
            if ($process.HasExited) {throw "Review process exited with $($process.ExitCode). See $stderr"}
            $null = & $Executable agent window tab list --pid $process.Id 2>$null
            $ready = $LASTEXITCODE -eq 0
        } while (!$ready -and [DateTime]::UtcNow -lt $deadline)
        if (!$ready) {throw "Review process did not open. See $stderr"}
        $details = @{}
        foreach ($entry in $Pages.GetEnumerator()) {
            if ($process.HasExited) {throw 'Review window stopped.'}
            if ($entry.Key -eq 'Labels') {
                # Overview shows the saved decision detail. Zoom back out for the editor capture.
                $zoom = if ([int]($Size.Split('x')[0]) -lt 1200) {0.53} else {1.0}
                $action = ConvertTo-Json -Depth 4 -Compress -InputObject @(
                    @{op='view'; viewport=@{center=@(11,0); zoom=$zoom; size=@(880,560)}}
                )
                $null = Invoke-ReviewCanvasCommand edit $routing --actions $action
            }
            $null = & $Executable agent window navigate $entry.Value --pid $process.Id --current
            if ($LASTEXITCODE -ne 0) {throw "Could not open $($entry.Value)"}
            # Give the renderer a chance to replace loading indicators with thumbnails.
            Start-Sleep -Milliseconds 1750
            if (($ImageBenchmark -or $JsonCanvas -or $References -or $Bends -or $Arrowheads -or $Groups -or $Flow -or $Styles) -and $entry.Value -match '^excalidraw/([0-9a-f-]+)(?:/zen(?:/off)?)?$') {
                # Use the viewport the editor just recorded. Put the first
                # upload boundary through the middle of the detail capture.
                $id = $Matches[1]
                if ($entry.Key -in 'Flow','Flow-Zen','Flow-Restored') {
                    $viewport = (Invoke-ReviewCanvasCommand show $id).summary.viewport
                    Write-Verbose "$Size $($entry.Key) viewport $($viewport.size -join 'x')"
                    if ($entry.Key -eq 'Flow') {
                        $normal = $viewport.size
                    } elseif ($entry.Key -eq 'Flow-Zen') {
                        if ($viewport.size[0] -le $normal[0] -or $viewport.size[1] -le $normal[1]) {
                            throw 'Zen mode should give the drawing more space on both axes.'
                        }
                    } elseif ($viewport.size[0] -ne $normal[0] -or $viewport.size[1] -ne $normal[1]) {
                        throw 'Leaving Zen should restore the previous editor layout.'
                    }
                }
                $action = '[{"op":"fit"}]'
                if ($entry.Key -in '4K-Detail','4K-Junction') {
                    $view = (Invoke-ReviewCanvasCommand show $id).summary.viewport
                    if ($entry.Key -eq '4K-Junction') {
                        $view.center = @(1968,1128)
                    } else {
                        $view.center = @(-1424,-536)
                    }
                    $view.zoom = 1.0
                    $details[$id] = $view
                    $action = ConvertTo-Json -Depth 4 -Compress -InputObject @(@{op='view'; viewport=$view})
                }
                $null = Invoke-ReviewCanvasCommand edit $id --actions $action
                if ($entry.Key -eq '4K-Junction') { Start-Sleep -Milliseconds 6200 }
                else { Start-Sleep -Milliseconds 4200 }
            }
            if ($entry.Key -eq '4K-Saved-Views') {
                # The first and last drawings are now zoomed to details. Keep
                # middle drawings fitted for a direct comparison in Overview.
                if ($details.Count -ne 2) {throw 'Expected both detail views.'}
                $latest = Invoke-ReviewCanvasCommand list
                foreach ($id in $details.Keys) {
                    $saved = ($latest.documents | Where-Object id -eq $id).viewport
                    $expected = $details[$id]
                    if (!$saved -or $saved.zoom -ne $expected.zoom -or
                            $saved.center[0] -ne $expected.center[0] -or $saved.center[1] -ne $expected.center[1] -or
                            $saved.size[0] -ne $expected.size[0] -or $saved.size[1] -ne $expected.size[1]) {
                        throw "Last view changed on return to Overview for $id"
                    }
                }
            }
            $variant = if ($FullColor) {'FullColor-'} else {''}
            $path = Join-Path $root "CT-Excalidraw-$variant$($entry.Key)-$Size.png"
            $null = & $Executable agent window capture $path --pid $process.Id
            if ($LASTEXITCODE -ne 0 -or !(Test-Path -LiteralPath $path)) {throw "Capture failed for $($entry.Key)"}
            Write-Output $path
        }
    } finally {
        if (!$process.HasExited) {
            $process.Refresh()
            if (!$process.CloseMainWindow() -or !$process.WaitForExit(15000)) {
                Write-Warning "Close review window $($process.Id) before rebuilding."
            }
        }
        $process.Dispose()
    }
}

try {
    if ($Crop) {
        # Render a fictional build dashboard at 3840 by 2160 with CT itself.
        # The source and the cropped document stay inside this review profile.
        function Add-ReviewPanel($X, $Y, $Width, $Height, $Color) {
            @{op='shape'; kind='rectangle'; bounds=@{x=$X; y=$Y; width=$Width; height=$Height}}
            @{op='style'; stroke=$Color; fill=$Color; weight=1}
        }
        function Add-ReviewCaption($X, $Y, $Text, $Color) {
            @{op='text'; at=@($X,$Y); text=$Text}
            @{op='style'; stroke=$Color}
        }
        $source = (Invoke-ReviewCanvasCommand new 'Build dashboard source').id
        $navy = '#182946'
        $gray = '#546680'
        $indigo = '#5344cb'
        $green = '#03765d'
        $content = @(
            Add-ReviewPanel 0 0 1280 720 '#e9eef7'
            Add-ReviewPanel 0 0 200 720 $navy
            Add-ReviewCaption 28 40 'Studio' '#ffffff'
            Add-ReviewPanel 14 109 170 48 '#384978'
            Add-ReviewCaption 28 120 'Builds' '#ffffff'
            Add-ReviewCaption 28 180 'Releases' '#bccce4'
            Add-ReviewCaption 28 240 'Artifacts' '#bccce4'
            Add-ReviewCaption 28 300 'Settings' '#bccce4'
            Add-ReviewCaption 260 38 'Workspace    /    Builds    /    0472' $gray
            Add-ReviewPanel 244 98 992 522 '#ffffff'
            Add-ReviewCaption 278 133 'Build 0472    /    Main branch' $navy
            Add-ReviewPanel 1032 123 166 44 '#d5faee'
            Add-ReviewCaption 1053 132 'All checks pass' $green
            Add-ReviewPanel 278 188 920 1 '#dfe6ee'
            Add-ReviewCaption 278 216 'Duration by stage' $gray
            Add-ReviewCaption 1059 216 'Total   4m 36s' $navy
            $i = 0
            foreach ($stage in @(
                @{name='Compile'; length=448; time='2m 06s'; color=$indigo}
                @{name='Tests'; length=312; time='1m 28s'; color='#2c72cd'}
                @{name='Package'; length=141; time='0m 40s'; color='#168879'}
                @{name='Publish'; length=78; time='0m 22s'; color='#dda42b'}
            )) {
                $y = 273 + 60*$i
                Add-ReviewCaption 278 $y $stage.name $navy
                Add-ReviewPanel 448 ($y+2) 600 20 '#e9eef7'
                Add-ReviewPanel 448 ($y+2) $stage.length 20 $stage.color
                Add-ReviewCaption 1112 $y $stage.time $navy
                $i++
            }
            Add-ReviewPanel 278 513 920 1 '#dfe6ee'
            Add-ReviewCaption 278 546 '256 tests passed' $green
            Add-ReviewCaption 1055 546 'No retries' $gray
            Add-ReviewCaption 260 654 'Showing one of 24 recent builds' $gray
            @{op='view'; viewport=@{center=@(640,360); size=@(1280,720); zoom=1}}
        )
        $null = Invoke-ReviewCanvasCommand edit $source --actions (ConvertTo-Json -InputObject $content -Depth 6 -Compress)
        $sourceFile = Join-Path $root 'CT-Build-Dashboard.png'
        $null = Invoke-ReviewCanvasCommand export $source $sourceFile --current-view --scale 3
        $board = (Invoke-ReviewCanvasCommand new 'Build duration').id
        $placed = Invoke-ReviewCanvasCommand image $board $sourceFile --x 0 --y 0 --width 1280
        $check = Invoke-ReviewCanvasCommand images $board
        if (($check.status.size -join 'x') -ne '3840x2160') {throw 'Expected a 4K source'}
        $save = Invoke-ReviewCanvasCommand edit $board --actions '[{"op":"crop","bounds":{"x":708,"y":270,"width":3024,"height":1614}}]'
        $frame = (Invoke-ReviewCanvasCommand show $board).drawing.elements[0]
        if ($frame.bounds.width -ne 1008 -or $frame.bounds.height -ne 538 -or
                $save.selection[0] -ne $placed.selection[0]) {throw 'Unexpected source crop or target'}
        $portable = Join-Path $root 'CT-Build-Duration.excalidraw'
        $null = Invoke-ReviewCanvasCommand export $board $portable
        $null = Invoke-ReviewCanvasCommand export $board (Join-Path $root 'CT-Build-Duration.png')
        $pages = [ordered]@{
            Image="excalidraw/$board"
            Crop="excalidraw/$board/crop"
            'Crop-Zen'="excalidraw/$board/zen"
        }
        foreach ($size in $Sizes) {
            $width = [int]$size.Split('x')[0]
            $zoom = if ($width -lt 850) {0.26} elseif ($width -lt 1200) {0.42} else {0.75}
            $view = ConvertTo-Json -InputObject @(@{op='view'; viewport=@{center=@(0,0); size=@(1024,640); zoom=$zoom}}) -Depth 5 -Compress
            $null = Invoke-ReviewCanvasCommand edit $board --actions $view
            Save-ReviewCanvasLayouts $size $pages
            $after = Invoke-ReviewCanvasCommand show $board
            if ($after.summary.revision.number -ne $save.revision.number) {throw 'Entering crop mode changed the drawing'}
        }
        [pscustomobject]@{Root=$root; Canvas=$board}
        return
    }
    if ($Styles) {
        # Differentiate ordinary, automatic and return paths with paint.
        # Both return paths share paint and retain independent paths and labels.
        $board = (Invoke-ReviewCanvasCommand new 'Publishing workflow').id
        $actions = @'
[
  {"op":"shape","kind":"rectangle","bounds":{"x":-344,"y":-43,"width":160,"height":86}},
  {"op":"style","stroke":"#3453b4","fill":"#eef2ff","weight":2.5},
  {"op":"label","text":"Draft"},
  {"op":"shape","kind":"rectangle","bounds":{"x":-80,"y":-43,"width":160,"height":86}},
  {"op":"style","stroke":"#b45309","fill":"#fff5db","weight":2.5},
  {"op":"label","text":"Review"},
  {"op":"shape","kind":"rectangle","bounds":{"x":184,"y":-43,"width":160,"height":86}},
  {"op":"style","stroke":"#087f5b","fill":"#e2f8ef","weight":2.5},
  {"op":"label","text":"Published"},
  {"op":"path","kind":"arrow","bind":true,"points":[[-176,0],[-88,0]]},
  {"op":"style","stroke":"#344767","weight":3.5},
  {"op":"path","kind":"arrow","bind":true,"points":[[88,0],[176,0]]},
  {"op":"style","stroke":"#344767","weight":3.5},
  {"op":"path","kind":"arrow","bind":true,"curved":true,"points":[[-264,-51],[-209,-152],[209,-152],[264,-51]]},
  {"op":"style","stroke":"#0d836e","weight":3.5,"pattern":"dotted"},
  {"op":"label","text":"Fast track"},
  {"op":"path","kind":"arrow","bind":true,"curved":true,"points":[[-32,51],[-67,144],[-229,144],[-264,51]]},
  {"op":"style","stroke":"#7451bd","weight":3,"pattern":"dashed"},
  {"op":"label","text":"Revise"}
]
'@
        $null = Invoke-ReviewCanvasCommand edit $board --actions $actions
        $paint = & $Executable --output-format json excalidraw copy-style $board | Out-String
        if ($LASTEXITCODE -ne 0) {throw 'Could not read the return arrow paint'}
        $next = @'
[
  {"op":"path","kind":"arrow","bind":true,"curved":true,"points":[[264,51],[229,144],[67,144],[32,51]]},
  {"op":"label","text":"Reopen"}
]
'@
        $null = Invoke-ReviewCanvasCommand edit $board --actions $next
        $null = Invoke-ReviewCanvasCommand edit $board --actions $paint
        $null = Invoke-ReviewCanvasCommand edit $board --actions '[{"op":"select","ids":[]},{"op":"fit"}]'
        $items = (Invoke-ReviewCanvasCommand show $board).drawing.elements
        $arrows = @($items | Where-Object kind -EQ arrow)
        $reopened = @($items | Where-Object { $_.label.original -ceq 'Reopen' })
        if ($reopened.Count -ne 1 -or $reopened[0].label.container_id -cne $arrows[4].id -or
                @($arrows | Where-Object { $_.bindings[0] -and $_.bindings[1] }).Count -ne 5 -or
                @($arrows | Where-Object stroke_style -EQ dashed).Count -ne 2 -or
                @($arrows | Where-Object stroke_style -EQ dotted).Count -ne 1) {
            throw 'Expected five connected arrows, including two returns and a fast path.'
        }
        $pages = [ordered]@{
            Styles="excalidraw/$board"
            'Styles-PNG'="excalidraw/$board/export/png"
            'Styles-Canvas'="excalidraw/$board/export/canvas"
            'Styles-Copy'="excalidraw/$board/export/excalidraw"
            'Styles-Import'="excalidraw/import"
        }
        Save-EditableCanvasExports $board 'CT-Publishing-Workflow'
        foreach ($size in $Sizes) { Save-ReviewCanvasLayouts $size $pages }
        [pscustomobject]@{Root=$root; Canvas=$board}
        return
    }
    if ($Flow) {
        # Make both tiers with the same branch action as the keyboard.
        # Derive the child IDs from each response, never from record names.
        $board = (Invoke-ReviewCanvasCommand new 'Ticket triage').id
        $seed = ConvertTo-Json -InputObject @(
            @{op='shape'; kind='rectangle'; bounds=@{x=-98; y=-36; width=196; height=72}}
            @{op='style'; stroke='#344767'; fill='#edf2fa'; rounded=$true; weight=2.5}
            @{op='label'; text='New ticket'}
            @{op='branch'; direction='down'; count=3}
        ) -Depth 5 -Compress
        $null = Invoke-ReviewCanvasCommand edit $board --actions $seed
        $nodes = @((Invoke-ReviewCanvasCommand show $board).drawing.elements |
            Where-Object { $_.kind -eq 'rectangle' -and $_.bounds.y -gt 0 } | Sort-Object { $_.bounds.x })
        if ($nodes.Count -ne 3) {throw 'Missing ticket types.'}
        $paths = @(
            @{Name='Bug report'; Next='Reproduce'; Stroke='#b54708'; Fill='#fff4de'}
            @{Name='Feature idea'; Next='Review scope'; Stroke='#6741d9'; Fill='#f3f0ff'}
            @{Name='Question'; Next='Send a reply'; Stroke='#087f5b'; Fill='#e6fcf5'}
        )
        $actions = @(
            for ($i=0; $i -lt $nodes.Count; $i++) {
                $path = $paths[$i]
                @{op='select'; ids=@($nodes[$i].id)}
                @{op='style'; stroke=$path.Stroke; fill=$path.Fill}
                @{op='label'; text=$path.Name}
                @{op='branch'; direction='down'}
                @{op='style'; fill='#ffffff'}
                @{op='label'; text=$path.Next}
            }
            @{op='select'; ids=@($nodes[1].id)}
            @{op='fit'}
        )
        $result = Invoke-ReviewCanvasCommand edit $board --actions (ConvertTo-Json -InputObject $actions -Depth 6 -Compress)
        $items = (Invoke-ReviewCanvasCommand show $board).drawing.elements
        if ($result.selection[0] -ne $nodes[1].id -or $items.Count -ne 20 -or
                @($items | Where-Object { $_.kind -eq 'arrow' -and $_.bindings[0] -and $_.bindings[1] }).Count -ne 6) {
            throw 'Each of the six children needs a bound connector.'
        }
        Save-EditableCanvasExports $board 'CT-Ticket-Triage'
        $pages = [ordered]@{
            Flow="excalidraw/$board"
            'Flow-Zen'="excalidraw/$board/zen"
            'Flow-Restored'="excalidraw/$board/zen/off"
            'Flow-Selection'="excalidraw/$board/export/png/selection"
            'Flow-SVG'="excalidraw/$board/export/svg/all"
        }
        foreach ($size in $Sizes) { Save-ReviewCanvasLayouts $size $pages }
        [pscustomobject]@{Root=$root; Canvas=$board}
        return
    }
    if ($Groups) {
        # Each tile has an outline, a labeled area and an independent registry
        # image. Deliberately offset both axes before aligning and spacing.
        $board = (Invoke-ReviewCanvasCommand new 'Release pipeline').id
        $tiles = @(
            @{X=-350; Y=-140; Text='Source code'; Icon='AzureDevOpsReposIcon'; Stroke='#6741d9'; Fill='#f3f0ff'}
            @{X=68; Y=-52; Text='Container image'; Icon='AzureContainerRegistryIcon'; Stroke='#1971c2'; Fill='#e7f5ff'}
            @{X=350; Y=-110; Text='Kubernetes'; Icon='AzureKubernetesServiceIcon'; Stroke='#087f5b'; Fill='#e6fcf5'}
        )
        $outlines = foreach ($tile in $tiles) {
            $x = $tile.X
            $y = $tile.Y
            $body = ConvertTo-Json -InputObject @(
                @{op='shape'; kind='rectangle'; bounds=@{x=($x-100); y=$y; width=200; height=192}}
                @{op='style'; stroke=$tile.Stroke; fill=$tile.Fill; rounded=$true}
            ) -Depth 5 -Compress
            $outline = (Invoke-ReviewCanvasCommand edit $board --actions $body).selection[0]
            $caption = ConvertTo-Json -InputObject @(
                @{op='shape'; kind='rectangle'; bounds=@{x=($x-94); y=($y+120); width=188; height=48}}
                @{op='style'; stroke='transparent'; fill='transparent'}
                @{op='label'; text=$tile.Text}
            ) -Depth 5 -Compress
            $label = (Invoke-ReviewCanvasCommand edit $board --actions $caption).selection[0]
            $icon = (Invoke-ReviewCanvasCommand icon $board $tile.Icon --x $x --y ($y+72) --width 76).selection[0]
            $group = ConvertTo-Json -InputObject @(
                @{op='select'; ids=@($outline,$label,$icon)}
                @{op='group'}
            ) -Depth 5 -Compress
            $null = Invoke-ReviewCanvasCommand edit $board --actions $group
            $outline
        }
        $arrows = ConvertTo-Json -Depth 6 -Compress -InputObject @(
            @{op='select_groups'; ids=$outlines}
            @{op='align'; direction='vertical_center'}
            @{op='distribute'; direction='horizontal'}
            @{op='path'; kind='arrow'; bind=$true; points=@(@(-244,0),@(-106,0))}
            @{op='style'; stroke='#495057'; weight=2.5}
            @{op='label'; text='Build'}
            @{op='path'; kind='arrow'; bind=$true; points=@(@(106,0),@(244,0))}
            @{op='style'; stroke='#495057'; weight=2.5}
            @{op='label'; text='Deploy'}
            @{op='select_groups'; ids=@($outlines[1])}
            @{op='fit'}
        )
        $result = Invoke-ReviewCanvasCommand edit $board --actions $arrows
        $items = (Invoke-ReviewCanvasCommand show $board).drawing.elements
        if ($result.selection.Count -ne 3 -or $items.Count -ne 16 -or
                @($items | Where-Object { $_.id -in $outlines -and $_.bounds.y -eq -96 }).Count -ne 3 -or
                @($items | Where-Object { $_.id -eq $outlines[1] -and $_.bounds.x -eq -100 }).Count -ne 1 -or
                @($items | Where-Object { $_.kind -eq 'arrow' -and $_.bindings[0] -and $_.bindings[1] }).Count -ne 2) {
            throw 'The group fixture requires independent aligned tiles and two connected arrows.'
        }
        $portable = Join-Path $root 'CT-Groups.excalidraw'
        $null = Invoke-ReviewCanvasCommand export $board $portable
        foreach ($extension in 'png','svg') {
            $null = Invoke-ReviewCanvasCommand export $board (Join-Path $root "CT-Groups.$extension") --embed-scene
        }
        $pages = [ordered]@{
            Groups="excalidraw/$board"
            'Groups-Overview'='excalidraw'
            Find="excalidraw/$board/find/Source code"
        }
        foreach ($size in $Sizes) { Save-ReviewCanvasLayouts $size $pages }
        foreach ($extension in 'png','svg') {
            $reopened = Invoke-ReviewCanvasCommand import (Join-Path $root "CT-Groups.$extension")
            $roundtrip = Join-Path $root "CT-Groups-$extension.excalidraw"
            $null = Invoke-ReviewCanvasCommand export $reopened.id $roundtrip
            if ((Get-FileHash -LiteralPath $roundtrip).Hash -ne (Get-FileHash -LiteralPath $portable).Hash) {
                throw "Reopening the grouped $extension changed the editable scene."
            }
        }
        [pscustomobject]@{Root=$root; Canvas=$board}
        return
    }
    if ($Arrowheads) {
        $board = (Invoke-ReviewCanvasCommand new 'Arrowheads').id
        $samples = @(
            @('Arrow', 'arrow'), @('Plain', $null),
            @('Bar', 'bar'), @('One', 'cardinality_one'),
            @('Circle', 'circle'), @('Many', 'cardinality_many'),
            @('Open circle', 'circle_outline'), @('One or many', 'cardinality_one_or_many'),
            @('Triangle', 'triangle'), @('Exactly one', 'cardinality_exactly_one'),
            @('Open triangle', 'triangle_outline'), @('Zero or one', 'cardinality_zero_or_one'),
            @('Diamond', 'diamond'), @('Zero or many', 'cardinality_zero_or_many'),
            @('Open diamond', 'diamond_outline'), @('Both ends', 'arrow')
        )
        $actions = @(
            @{op='shape'; kind='rectangle'; bounds=@{x=-382; y=-267; width=200; height=74}}
            @{op='style'; stroke='#364fc7'; fill='#edf2ff'; rounded=$true}
            @{op='label'; text='Account'}
            @{op='shape'; kind='rectangle'; bounds=@{x=182; y=-267; width=200; height=74}}
            @{op='style'; stroke='#087f5b'; fill='#d3f9d8'; rounded=$true}
            @{op='label'; text='Order'}
            @{op='path'; kind='arrow'; bind=$true; points=@(@(-176,-230),@(176,-230))}
            @{op='style'; stroke='#495057'}
            @{op='arrowhead'; at='start'; shape='cardinality_exactly_one'}
            @{op='arrowhead'; at='end'; shape='cardinality_zero_or_many'}
            @{op='label'; text='places'}
            for ($i = 0; $i -lt $samples.Count; $i++) {
                $x = if ($i % 2) {38} else {-376}
                $y = [int][Math]::Floor($i / 2) * 48 - 135
                $ink = if ($i % 2) {'#087f5b'} else {'#364fc7'}
                @{op='text'; at=@($x,($y - 12)); text=$samples[$i][0]}
                @{op='style'; stroke='#343a40'}
                @{op='path'; kind='arrow'; points=@(@(($x+184),$y),@(($x+330),$y))}
                @{op='style'; stroke=$ink; weight=2.5}
                @{op='arrowhead'; at='end'; shape=$samples[$i][1]}
                if ($i -eq $samples.Count - 1) { @{op='arrowhead'; at='start'; shape='diamond_outline'} }
            }
            @{op='select'; ids=@()}
            @{op='fit'}
        )
        $batch = ConvertTo-Json -InputObject $actions -Depth 7 -Compress
        $null = Invoke-ReviewCanvasCommand edit $board --actions $batch
        foreach ($extension in 'png','svg','excalidraw') {
            $null = Invoke-ReviewCanvasCommand export $board (Join-Path $root "CT-Arrowheads.$extension")
        }
        $pages = [ordered]@{Arrowheads="excalidraw/$board"}
        foreach ($size in $Sizes) { Save-ReviewCanvasLayouts $size $pages }
        [pscustomobject]@{Root=$root; Canvas=$board}
        return
    }
    if ($Bends) {
        $board = (Invoke-ReviewCanvasCommand new 'Review cycle').id
        $actions = @'
[
  {"op":"shape","kind":"rectangle","bounds":{"x":-330,"y":-143,"width":184,"height":92}},
  {"op":"style","stroke":"#364fc7","fill":"#edf2ff","rounded":true},
  {"op":"label","text":"Draft"},
  {"op":"shape","kind":"rectangle","bounds":{"x":146,"y":-143,"width":184,"height":92}},
  {"op":"style","stroke":"#087f5b","fill":"#d3f9d8","rounded":true},
  {"op":"label","text":"Review"},
  {"op":"path","kind":"arrow","bind":true,"points":[[-138,-97],[138,-97]]},
  {"op":"style","stroke":"#495057","weight":2.5},
  {"op":"label","text":"Submit"},
  {"op":"path","kind":"arrow","bind":true,"points":[[238,-43],[-238,-43]],"curved":true},
  {"op":"insert_point","index":1,"at":[182,112]},
  {"op":"insert_point","index":2,"at":[-182,112]},
  {"op":"style","stroke":"#6741d9","weight":3},
  {"op":"label","text":"Needs changes"},
  {"op":"fit"}
]
'@
        $null = Invoke-ReviewCanvasCommand edit $board --actions $actions
        $pages = [ordered]@{Bends="excalidraw/$board"}
        foreach ($size in $Sizes) { Save-ReviewCanvasLayouts $size $pages }
        [pscustomobject]@{Root=$root; Canvas=$board}
        return
    }
    if ($References) {
        $board = (Invoke-ReviewCanvasCommand new 'Architecture references').id
        $cards = @(
            @{Title='Storage'; Icon='AzureStorageAccountIcon'; Query='storage account'; Color='#1971c2'},
            @{Title='Secrets'; Icon='AzureKeyVaultIcon'; Query='key vault'; Color='#087f5b'},
            @{Title='Cluster'; Icon='AzureKubernetesServiceIcon'; Query='kubernetes service'; Color='#6741d9'}
        )
        for ($i = 0; $i -lt $cards.Count; $i++) {
            $card = $cards[$i]
            $y = $i * 154 - 154
            $null = Invoke-ReviewCanvasCommand icon $board $card.Icon --x -238 --y $y --width 64
            $actions = ConvertTo-Json -Depth 6 -Compress -InputObject @(
                @{op='path'; kind='arrow'; points=@(@(-180,$y),@(-116,$y))},
                @{op='style'; stroke=$card.Color},
                @{op='text'; at=@(-91,($y - 75)); text=$card.Title},
                @{op='style'; stroke=$card.Color},
                @{op='reference'; at=@(-91,($y - 43)); address='ct excalidraw list'},
                @{op='set_reference'; address=('ct excalidraw icons "' + $card.Query + '"')},
                @{op='style'; stroke=$card.Color},
                @{op='select'; ids=@()},
                @{op='fit'}
            )
            $null = Invoke-ReviewCanvasCommand edit $board --actions $actions
        }
        $pages = [ordered]@{References="excalidraw/$board"; 'References-Overview'='excalidraw'}
        foreach ($size in $Sizes) { Save-ReviewCanvasLayouts $size $pages }
        [pscustomobject]@{Root=$root; Canvas=$board}
        return
    }
    if ($ImageBenchmark) {
        $previousBenchmarkProfile = $env:CT_CANVAS_BENCHMARK_PROFILE
        Push-Location (Join-Path $PSScriptRoot '..')
        try {
            $env:CT_CANVAS_BENCHMARK_PROFILE = $env:CLOUD_TERRASTODON_PROFILE
            $test = if ($FullColor -and $Include1024) {
                'canvas_benchmark::thousand_full_color_4k_screenshots'
            } elseif ($Include1024) {
                'canvas_benchmark::thousand_4k_screenshots'
            } elseif ($FullColor -and $Include256) {
                'canvas_benchmark::full_color_4k_contact_sheet'
            } elseif ($FullColor) {
                'canvas_benchmark::full_color_4k_screenshots'
            } elseif ($Include256) {
                'canvas_benchmark::large_4k_contact_sheet'
            } else {
                'canvas_benchmark::distinct_4k_screenshots'
            }
            cargo test --quiet --locked --offline -p cloud_terrastodon_ui_egui --lib -- $test --ignored --nocapture --test-threads=1
            if ($LASTEXITCODE -ne 0) {throw '4K canvas benchmark failed.'}
        } finally {
            Pop-Location
            $env:CT_CANVAS_BENCHMARK_PROFILE = $previousBenchmarkProfile
        }
        $catalog = Invoke-ReviewCanvasCommand list
        if ($catalog.errors.Count) {throw ($catalog.errors -join [Environment]::NewLine)}
        $drawings = @($catalog.documents)
        $pages = [ordered]@{}
        $counts = if ($Include1024) { 1024,256,64,16,1 } elseif ($Include256) { 256,64,16,1 } else { 64,16,1 }
        foreach ($count in $counts) {
            $drawing = @($drawings | Where-Object { $_.elements -eq $count })
            if ($drawing.Count -ne 1) {throw "Expected one drawing containing $count screenshots"}
            $pages["4K-$count"] = "excalidraw/$($drawing[0].id)"
        }
        $pages['4K-Overview'] = 'excalidraw'
        $pages['4K-Detail'] = $pages['4K-1']
        $pages['4K-Junction'] = $pages["4K-$($counts[0])"]
        $pages['4K-Saved-Views'] = 'excalidraw'
        foreach ($size in $Sizes) {
            Save-ReviewCanvasLayouts $size $pages
        }
        [pscustomobject]@{Root=$root; Drawings=$drawings.Count}
        return
    }
    $fixtures = (Resolve-Path (Join-Path $PSScriptRoot '../crates/excalidraw/tests/fixtures')).Path
    $null = Invoke-ReviewCanvasCommand add-folder $fixtures
    $source = Join-Path $fixtures 'jsoncanvas/sample.canvas'
    $sample = (Invoke-ReviewCanvasCommand import $source).id
    if ($JsonCanvas) {
        $reference = Get-Content -LiteralPath $source -Raw | ConvertFrom-Json
        $edited = (Invoke-ReviewCanvasCommand copy $sample 'Documentation').id
        $captions = ConvertTo-Json -Depth 5 -Compress -InputObject @(
            @{op='select'; ids=@($reference.nodes[0].id)}
            @{op='set_text'; text='Documentation'}
            @{op='select'; ids=@($reference.edges[0].id)}
            @{op='set_text'; text='Read'}
            @{op='select'; ids=@()}
        )
        $null = Invoke-ReviewCanvasCommand edit $edited --actions $captions
        $pages = [ordered]@{
            'JSON-Canvas' = "excalidraw/$sample"
            'JSON-Edited' = "excalidraw/$edited"
        }
        foreach ($size in $Sizes) {
            Save-ReviewCanvasLayouts $size $pages
        }
        foreach ($extension in 'svg', 'png', 'canvas') {
            $null = Invoke-ReviewCanvasCommand export $sample (Join-Path $root "sample.$extension")
            $null = Invoke-ReviewCanvasCommand export $edited (Join-Path $root "edited.$extension")
        }
        [pscustomobject]@{Root=$root; Canvas=$sample; Edited=$edited}
        return
    }
    $routing = (Invoke-ReviewCanvasCommand new 'Incident routing').id
    $steps = @'
[
  {"op":"shape","kind":"rectangle","bounds":{"x":-388,"y":-40,"width":168,"height":80}},
  {"op":"style","stroke":"#364fc7","fill":"#edf2ff"},
  {"op":"label","text":"New alert"},
  {"op":"shape","kind":"diamond","bounds":{"x":-107,"y":-86,"width":214,"height":172}},
  {"op":"style","stroke":"#e67700","fill":"#fff3bf"},
  {"op":"label","text":"Critical?"},
  {"op":"shape","kind":"rectangle","bounds":{"x":230,"y":-142,"width":180,"height":80}},
  {"op":"style","stroke":"#c92a2a","fill":"#ffe3e3"},
  {"op":"label","text":"Page on-call"},
  {"op":"shape","kind":"rectangle","bounds":{"x":230,"y":62,"width":180,"height":80}},
  {"op":"style","stroke":"#2b8a3e","fill":"#d3f9d8"},
  {"op":"label","text":"Queue task"},
  {"op":"path","kind":"arrow","points":[[-210,0],[-117,0]],"bind":true},
  {"op":"path","kind":"arrow","points":[[67,-39],[145,-102],[220,-102]],"curved":true,"bind":true},
  {"op":"label","text":"Yes"},
  {"op":"path","kind":"arrow","points":[[67,39],[145,102],[220,102]],"curved":true,"bind":true},
  {"op":"label","text":"No"},
  {"op":"select","ids":[]},
  {"op":"view","viewport":{"center":[158,0],"zoom":1.25,"size":[760,472]}}
]
'@
    $null = Invoke-ReviewCanvasCommand edit $routing --actions $steps
    $diagram = (Invoke-ReviewCanvasCommand new 'Release pipeline').id
    $steps = @'
[
  {"op":"shape","kind":"rectangle","bounds":{"x":-382,"y":-161,"width":194,"height":134}},
  {"op":"style","stroke":"#5f3dc4","fill":"#f3f0ff"},
  {"op":"text","at":[-316,-69],"text":"Repos"},
  {"op":"shape","kind":"rectangle","bounds":{"x":-97,"y":-161,"width":194,"height":134}},
  {"op":"style","stroke":"#1864ab","fill":"#e7f5ff"},
  {"op":"text","at":[-83,-69],"text":"Container registry"},
  {"op":"shape","kind":"rectangle","bounds":{"x":188,"y":-161,"width":194,"height":134}},
  {"op":"style","stroke":"#087f5b","fill":"#e6fcf5"},
  {"op":"text","at":[231,-69],"text":"Kubernetes"},
  {"op":"path","kind":"arrow","bind":true,"points":[[-178,-94],[-109,-94]]},
  {"op":"style","stroke":"#495057","weight":2.5},
  {"op":"path","kind":"arrow","bind":true,"points":[[107,-94],[176,-94]]},
  {"op":"style","stroke":"#495057","weight":2.5},
  {"op":"shape","kind":"rectangle","bounds":{"x":188,"y":89,"width":194,"height":134}},
  {"op":"style","stroke":"#0b7285","fill":"#e3fafc"},
  {"op":"text","at":[249,181],"text":"Storage"},
  {"op":"shape","kind":"rectangle","bounds":{"x":-97,"y":89,"width":194,"height":134}},
  {"op":"style","stroke":"#e67700","fill":"#fff9db"},
  {"op":"text","at":[-42,181],"text":"Key vault"},
  {"op":"path","kind":"arrow","bind":true,"points":[[285,-16],[285,77]]},
  {"op":"style","stroke":"#495057","weight":2.5},
  {"op":"label","text":"Write"},
  {"op":"path","kind":"arrow","bind":true,"points":[[219,-16],[181,35],[61,44],[16,78]],"curved":true},
  {"op":"style","stroke":"#495057","weight":2.5},
  {"op":"label","text":"Read"},
  {"op":"text","at":[-378,102],"text":"Runtime access"},
  {"op":"style","stroke":"#364fc7"},
  {"op":"text","at":[-378,143],"text":"Read secrets and\npersist build output."},
  {"op":"style","stroke":"#495057"},
  {"op":"select","ids":[]}
]
'@
    $null = Invoke-ReviewCanvasCommand edit $diagram --actions $steps
    $icons = @(
        @{Name='AzureDevOpsReposIcon'; X=-285; Y=-109}
        @{Name='AzureContainerRegistryIcon'; X=0; Y=-109}
        @{Name='AzureKubernetesServiceIcon'; X=285; Y=-109}
        @{Name='AzureKeyVaultIcon'; X=0; Y=141}
        @{Name='AzureStorageAccountIcon'; X=285; Y=141}
    )
    foreach ($icon in $icons) {
        $null = Invoke-ReviewCanvasCommand icon $diagram $icon.Name --x $icon.X --y $icon.Y --width 62
    }
    $view = '[{"op":"select","ids":[]},{"op":"view","viewport":{"center":[0,31],"zoom":1.0,"size":[890,600]}}]'
    $null = Invoke-ReviewCanvasCommand edit $diagram --actions $view
    $pages = [ordered]@{
        'Overview' = 'excalidraw'
        'Editor' = "excalidraw/$diagram"
        'Labels' = "excalidraw/$routing"
        'Export' = "excalidraw/$diagram/export"
        'History' = "excalidraw/$diagram/history"
        'Folders' = 'excalidraw/folders'
    }
    foreach ($size in $Sizes) {
        if ([int]($size.Split('x')[0]) -lt 1200) {
            $view = '[{"op":"view","viewport":{"center":[0,31],"zoom":0.55,"size":[505,400]}}]'
            $null = Invoke-ReviewCanvasCommand edit $diagram --actions $view
        }
        Save-ReviewCanvasLayouts $size $pages
    }
    [pscustomobject]@{Root=$root; Canvas=$diagram; Detail=$routing}
}
finally {
    $env:CLOUD_TERRASTODON_PROFILE = $previousProfile
    $env:CTMP_HOME = $previousMods
}
