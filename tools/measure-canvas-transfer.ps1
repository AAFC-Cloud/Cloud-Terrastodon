#Requires -Version 7.3
# Compare portable transfer with reopening managed scenes in real CT processes.
# For file tests first create a synthetic profile with review-canvas.ps1 -ImageBenchmark.
# Use -ReplayViews to reopen the identical grids and redraw them without a new import.
# Use -PasteBurst for a separate headless editor run with synthetic capture callbacks.
[CmdletBinding(DefaultParameterSetName='Files')]
param(
    [Parameter(Mandatory, ParameterSetName='Replay')] [switch] $ReplayViews,
    [Parameter(Mandatory, ParameterSetName='Replay')]
    [Parameter(Mandatory, ParameterSetName='Files')] [string] $ReviewRoot,
    [Parameter(ParameterSetName='Files')] [switch] $StaticExports,
    [Parameter(ParameterSetName='Replay')]
    [Parameter(ParameterSetName='Files')] [string] $Executable = (Join-Path $PSScriptRoot '../target/debug/cloud_terrastodon.exe'),
    [Parameter(Mandatory, ParameterSetName='Paste')] [switch] $PasteBurst,
    [Parameter(ParameterSetName='Paste')] [switch] $FullColor,
    [Parameter(ParameterSetName='Replay')]
    [Parameter(ParameterSetName='Paste')] [switch] $CompareThumbnails,
    [ValidateNotNullOrEmpty()] [ValidateRange(1, [int]::MaxValue)] [int[]] $Counts = @(1,16,64),
    [string] $FixtureRoot = (Join-Path ([IO.Path]::GetTempPath()) ("ct-canvas-transfer-" + [guid]::NewGuid()))
)

$ErrorActionPreference = 'Stop'
if (!$PasteBurst) {
    $Executable = (Resolve-Path -LiteralPath $Executable).Path
    $source = (Resolve-Path -LiteralPath (Join-Path $ReviewRoot 'profile')).Path
}
if (Test-Path -LiteralPath $FixtureRoot) {throw 'Choose a new fixture directory.'}
$root = (New-Item -ItemType Directory -Path $FixtureRoot).FullName
$profilePath = Join-Path $root 'profile'
$measurements = [Collections.Generic.List[object]]::new()
$staticFiles = [Collections.Generic.List[object]]::new()

function Measure-CanvasProcess {
    param([string] $Program, [string] $ProfilePath, [int] $Images, [string] $Operation, [string[]] $Arguments, [bool] $Individual = $false)
    $info = [Diagnostics.ProcessStartInfo]::new($Program)
    $info.UseShellExecute = $false
    $info.CreateNoWindow = $true
    $info.WindowStyle = 'Hidden'
    $info.RedirectStandardOutput = $true
    $info.RedirectStandardError = $true
    $info.Environment['CLOUD_TERRASTODON_PROFILE'] = $ProfilePath
    $info.Environment['CTMP_HOME'] = Join-Path $root 'mods'
    if ($PasteBurst) {
        $info.Environment['CT_CANVAS_BURST_COUNT'] = "$Images"
        $info.Environment['CT_CANVAS_BURST_INDIVIDUAL'] = $Individual.ToString().ToLowerInvariant()
    } elseif ($Operation -eq 'replay-views') {
        $info.Environment['CT_CANVAS_GRID_PROFILE'] = $ProfilePath
        $info.Environment['CT_CANVAS_GRID_ID'] = [string]$drawings[$Images].id
        $info.Environment['CT_CANVAS_GRID_COUNT'] = "$Images"
        $info.Environment['CT_CANVAS_GRID_INDIVIDUAL'] = $Individual.ToString().ToLowerInvariant()
    }
    foreach ($arg in $Arguments) {
        $info.ArgumentList.Add($arg)
    }
    $peak = 0L
    $privatePeak = 0L
    $watch = [Diagnostics.Stopwatch]::StartNew()
    $process = [Diagnostics.Process]::Start($info)
    try {
        $out = $process.StandardOutput.ReadToEndAsync()
        $err = $process.StandardError.ReadToEndAsync()
        do {
            try {
                $process.Refresh()
                $peak = [Math]::Max($peak, $process.PeakWorkingSet64)
                $privatePeak = [Math]::Max($privatePeak, $process.PrivateMemorySize64)
            } catch {
                if (!$process.HasExited) {throw}
            }
        } while (!$process.WaitForExit(10))
        $watch.Stop()
        $stderr = $err.GetAwaiter().GetResult()
        $stdout = $out.GetAwaiter().GetResult()
        if ($process.ExitCode -ne 0) {throw "$Operation failed ($($process.ExitCode)) $stderr $stdout"}
        $row = [pscustomobject]@{
            Images = $Images
            Operation = $Operation
            WallMs = $watch.ElapsedMilliseconds
            CpuMs = [Math]::Round($process.TotalProcessorTime.TotalMilliseconds)
            PeakWorkingSetMiB = [Math]::Round($peak / 1MB, 2)
            SampledPrivateMiB = [Math]::Round($privatePeak / 1MB, 2)
        }
        $measurements.Add($row)
        Write-Verbose ($row | ConvertTo-Json -Compress)
        $stdout
    } finally {
        $process.Dispose()
    }
}

function Add-CanvasSampleFields([object] $Row, [string] $Fields) {
    foreach ($field in ($Fields -split ' ')) {
        $key, $value = $field -split '=', 2
        if (!$key -or !$value) { throw "Invalid benchmark field '$field'" }
        $Row | Add-Member -NotePropertyName $key -NotePropertyValue $value
    }
}

function Invoke-CanvasTransfer {
    param([string] $ProfilePath, [int] $Images, [string] $Operation, [string[]] $Arguments)
    $argsForCT = @('--output-format', 'json', 'excalidraw') + $Arguments
    Measure-CanvasProcess $Executable $ProfilePath $Images $Operation $argsForCT | ConvertFrom-Json
}

Write-Host "Synthetic transfer directory $root"
if (!$PasteBurst) {
    $drawings = @{}
    $catalog = Invoke-CanvasTransfer $source 0 'list' @('list')
    if ($catalog.errors.Count) {
        throw "CT found $($catalog.documents.Count) drawings in an incomplete 4K fixture. Catalog errors ($($catalog.errors.Count))`n$($catalog.errors -join [Environment]::NewLine)"
    }
    $sizes = switch ($catalog.documents.Count) {
        3 { 1,16,64 }
        4 { 1,16,64,256 }
        5 { 1,16,64,256,1024 }
        default { throw "Expected 3, 4 or 5 synthetic 4K drawings. Found $($catalog.documents.Count)." }
    }
    foreach ($count in $sizes) {
        $title = if ($count -eq 1) {'1 screenshot'} else {"$count screenshots"}
        $rows = @($catalog.documents | Where-Object {
            $_.elements -eq $count -and $_.title -eq $title -and $_.revision.change -eq 'Paste fixture' -and !$_.source
        })
        if ($rows.Count -ne 1) {throw "Missing synthetic drawing $title"}
        $drawings[$count] = $rows[0]
    }
    if ($ReplayViews -or $PSBoundParameters.ContainsKey('Counts')) {
        foreach ($count in $Counts) {
            if (!$drawings.ContainsKey($count)) {throw "Generate a fixture containing $count screenshots first."}
        }
    }
    if ($ReplayViews) {
        # Keep process metrics for the measured views only.
        $measurements.Clear()
    } elseif ($PSBoundParameters.ContainsKey('Counts')) {
        # File outputs use each count as their name. Keep the fixture's numeric order.
        $sizes = @($sizes | Where-Object { $_ -in $Counts })
    }
}
if ($PasteBurst -or $ReplayViews) {
    $results = [Collections.Generic.List[object]]::new()
    # Use Cargo's artifact record to run only this exact test. Starting a fresh
    # test process per count excludes compilation and earlier allocator peaks.
    Push-Location (Join-Path $PSScriptRoot '..')
    $stream = $null
    try {
        $artifacts = @(cargo test --offline --locked -p cloud_terrastodon_ui_egui --lib --no-run --message-format=json-render-diagnostics |
            ForEach-Object { $_ | ConvertFrom-Json -Depth 32 } |
            Where-Object { $_.reason -eq 'compiler-artifact' -and $_.target.name -eq 'cloud_terrastodon_ui_egui' -and $_.executable -and $_.profile.test })
        if ($LASTEXITCODE -ne 0 -or $artifacts.Count -ne 1) {throw 'Could not identify the CT editor test executable.'}
        $test = if ($ReplayViews) {
            'canvas::canvas_benchmark::replay_managed_grid'
        } elseif ($FullColor) {
            'canvas::canvas_interaction_tests::full_color_burst_keeps_the_surface_interactive'
        } else {
            'canvas::canvas_interaction_tests::burst_pastes_keep_the_surface_interactive'
        }
        $operation = if ($ReplayViews) { 'replay-views' } elseif ($FullColor) { 'full-color-burst' } else { 'paste-burst' }
        $arguments = @('--ignored', '--exact', $test, '--nocapture', '--test-threads=1')
        # Claim the results path even when the first trial takes minutes.
        # Flush each completed row so it stays readable during the next trial.
        $stream = [IO.File]::Open((Join-Path $root 'measurements.csv'), 'CreateNew', 'Write', 'Read')
        $header = $null
        # Balance the two modes across the run to reduce sensitivity to a
        # change in system load. Each trial still starts a new process.
        $trials = foreach ($images in $Counts) {
            $order = if ($CompareThumbnails) { $true, $false, $false, $true } else { $false }
            foreach ($individual in $order) {
                [pscustomobject]@{ Count = $images; Individual = $individual }
            }
        }
        foreach ($trial in $trials) {
            $count = $trial.Count
            $trialProfile = if ($ReplayViews) { $source } else { $profilePath }
            $output = Measure-CanvasProcess $artifacts[0].executable $trialProfile $count $operation $arguments $trial.Individual
            if ($output -notmatch '1 passed; 0 failed') { throw "Missing editor measurement. $output" }
            $shared = [int](!$trial.Individual)
            if ($ReplayViews) {
                if ($output -notmatch "CTCANVAS replay=$count shared=$shared\b") {throw 'Unexpected replay mode'}
                $runs = [regex]::Matches($output, 'CTCANVAS (count=\d+ view=[^\r\n]+)')
                $expected = if ($count -eq 1) {3} elseif ($count -eq 16) {5} else {6}
                if ($runs.Count -ne $expected) { throw "Missing replay views. $output" }
                $moves = [regex]::Matches($output,'CTCANVAS (transition_frames=[^\r\n]+)')
                if ($moves.Count -ne [int]($count -ge 64)) { throw "Unexpected transition metrics. $output" }
                if ($moves.Count -eq 1) {
                    $move = $moves[0]
                    $motion = [pscustomobject]@{Trial=$measurements.Count; Images=$count; shared=$shared}
                    Add-CanvasSampleFields $motion ($move.Groups[1].Value)
                    $motion | Export-Csv -LiteralPath (Join-Path $root 'transitions.csv') -Append -NoTypeInformation
                    Write-Host "$($move.Value) count=$count shared=$shared"
                }
            } else {
                $runs = [regex]::Matches($output, 'CTCANVAS (burst=[^\r\n]+)')
                if ($runs.Count -ne 1) { throw "Missing burst measurement. $output" }
            }
            foreach ($run in $runs) {
                $fields = $run.Groups[1].Value
                $row = $measurements[-1].PSObject.Copy()
                if ($ReplayViews) {
                    # Process totals cover all views in this trial.
                    $row | Add-Member -NotePropertyName Trial -NotePropertyValue $measurements.Count
                    $fields += " shared=$shared"
                }
                Add-CanvasSampleFields $row $fields
                $observed = if ($ReplayViews) { $row.count } else { $row.burst }
                if ([int]$observed -ne $count) { throw 'Unexpected image count' }
                if ([int]$row.shared -ne $shared) { throw 'Unexpected texture mode' }
                $results.Add($row)
                $columns, $data = $row | ConvertTo-Csv -NoTypeInformation
                if ($null -eq $header) {
                    $header = $columns
                    $data = $header + [Environment]::NewLine + $data
                } elseif ($columns -cne $header) {
                    throw "Inconsistent measurement columns for $count images. $columns"
                }
                $bytes = [Text.Encoding]::UTF8.GetBytes($data + [Environment]::NewLine)
                $stream.Write($bytes, 0, $bytes.Length)
                $stream.Flush()
                Write-Host "CTCANVAS $fields"
            }
        }
    } finally {
        if ($stream) { $stream.Dispose() }
        Pop-Location
    }
    $results
    return
}
$inputs = (New-Item -ItemType Directory -Path (Join-Path $root 'inputs')).FullName
foreach ($count in $sizes) {
    $rows = @($drawings[$count])
    $title = $rows[0].title
    if ($StaticExports) {
        $svg = Join-Path $root "$count.svg"
        $png = Join-Path $root "$count.png"
        $null = Invoke-CanvasTransfer $source $count 'svg' @('export', $rows[0].id, $svg)
        $null = Invoke-CanvasTransfer $source $count 'png' @('export', $rows[0].id, $png)
        # Read only the dimensions. Loading the entire flattened drawing
        # into a desktop bitmap can need more than eight GiB.
        $xml = [Xml.XmlReader]::Create($svg)
        try {
            $null = $xml.MoveToContent()
            if ($xml.LocalName -ne 'svg') {throw 'Missing SVG root.'}
            $width = [int]$xml.GetAttribute('width')
            $height = [int]$xml.GetAttribute('height')

            # Check the full-resolution embedded PNGs in stacking order.
            # Read one attribute at a time, keeping the rest on disk.
            $row = $rows[0]
            if ($row.id -cnotmatch '^[0-9a-f-]{36}$' -or $row.revision.scene -ne 1) {
                throw 'Unexpected fixture revision.'
            }
            $scenePath = Join-Path $source "config/canvases/documents/$($row.id)/scene-1.json"
            $scene = Get-Content -LiteralPath $scenePath -Raw | ConvertFrom-Json -AsHashtable
            $index = 0
            $prefix = 'data:image/png;base64,'
            while ($xml.ReadToFollowing('image', 'http://www.w3.org/2000/svg')) {
                $uri = $xml.GetAttribute('href', 'http://www.w3.org/1999/xlink')
                if (!$uri -or !$uri.StartsWith($prefix, [StringComparison]::Ordinal) -or $index -ge $count) {
                    throw "Unexpected SVG image for $title"
                }
                $id = $scene.files[$scene.elements[$index].fileId].digest
                if (!$id -or $id -cnotmatch '^[a-f0-9]{64}$') {throw 'Unexpected asset name.'}
                $original = Get-FileHash -LiteralPath (Join-Path $source "config/canvases/assets/$id")
                $data = [Convert]::FromBase64String($uri.Substring($prefix.Length))
                if ([Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($data)) -cne $original.Hash) {
                    throw "Changed SVG image $index in $title"
                }
                $index++
            }
            if ($index -ne $count) {throw "Missing SVG images for $title"}
        } finally { $xml.Dispose() }
        $file = [IO.File]::OpenRead($png)
        try {
            $header = [byte[]]::new(24)
            $file.ReadExactly($header, 0, $header.Length)
        } finally { $file.Dispose() }
        $columns = [Math]::Sqrt($count)
        if ([Convert]::ToHexString($header, 0, 8) -ne '89504E470D0A1A0A' -or
            [Net.IPAddress]::NetworkToHostOrder([BitConverter]::ToInt32($header, 16)) -ne $width -or
            [Net.IPAddress]::NetworkToHostOrder([BitConverter]::ToInt32($header, 20)) -ne $height -or
            $width -lt 3840 * $columns -or $height -lt 2160 * $columns) {
            throw "Unexpected output dimensions for $title"
        }
        foreach ($path in $svg, $png) {
            $record = [pscustomobject]@{
                File = Split-Path -Leaf $path
                Width = $width
                Height = $height
                Bytes = (Get-Item -LiteralPath $path).Length
                SHA256 = (Get-FileHash -LiteralPath $path).Hash
            }
            $staticFiles.Add($record)
            Write-Host ("Verified " + ($record | ConvertTo-Json -Compress))
        }
        continue
    }
    $path = Join-Path $inputs "$count.excalidraw"
    $copy = Join-Path $root "$count-roundtrip.excalidraw"
    $null = Invoke-CanvasTransfer $source $count 'export' @('export', $rows[0].id, $path)
    $imported = Invoke-CanvasTransfer $profilePath $count 'import' @('import', $path)
    if ($imported.elements -ne $count) {throw 'Unexpected imported element count.'}
    $scene = Join-Path $profilePath "config/canvases/documents/$($imported.id)/scene-0.json"
    foreach ($pass in 1..3) {
        $view = Invoke-CanvasTransfer $profilePath $count "show-$pass" @('show', $imported.id)
        if ($view.drawing.elements.Count -ne $count -or $view.drawing.warnings.Count) {
            throw 'Unexpected managed scene.'
        }
    }
    $null = Invoke-CanvasTransfer $profilePath $count 're-export' @('export', $imported.id, $copy)
    $digest = (Get-FileHash -LiteralPath $path).Hash
    if ((Get-FileHash -LiteralPath $copy).Hash -ne $digest) {throw "Transfer changed $count-image scene."}
    Write-Host "Verified $title, $((Get-Item -LiteralPath $path).Length) portable bytes, $((Get-Item -LiteralPath $scene).Length) managed scene bytes, SHA256 $digest"

    # Use a separate, initially empty library. Reusing the import library
    # would hide failures to transfer bytes behind content deduplication.
    $selection = Join-Path $root "$count.selection.json"
    $destination = Join-Path $root "paste-$count"
    $null = Invoke-CanvasTransfer $profilePath $count 'select-all' @('edit', $imported.id, '--actions', '[{"op":"select_all"}]')
    $null = Invoke-CanvasTransfer $profilePath $count 'copy-elements' @('copy-elements', $imported.id, $selection)
    $blank = Invoke-CanvasTransfer $destination $count 'new' @('new', 'Paste destination')
    $pasted = Invoke-CanvasTransfer $destination $count 'paste-elements' @('paste-elements', $blank.id, $selection, '--x', '0', '--y', '0')
    if ($pasted.elements -ne $count -or $pasted.revision.number -ne 1) {throw 'Paste should be a single edit.'}
    $pastedPath = Join-Path $destination "config/canvases/documents/$($blank.id)/scene-1.json"
    $before = Get-Content -Raw -LiteralPath $scene | ConvertFrom-Json
    $after = Get-Content -Raw -LiteralPath $pastedPath | ConvertFrom-Json
    $originals = @($before.files.PSObject.Properties.Value.digest | Sort-Object)
    $restored = @($after.files.PSObject.Properties.Value.digest | Sort-Object)
    if ($originals.Count -ne $count -or ($originals -join ',') -cne ($restored -join ',')) {
        throw 'Clipboard transfer changed the original image digests.'
    }
    if ($after.elements.id | Where-Object {$_ -in $before.elements.id}) {throw 'Paste reused a source element ID.'}
    foreach ($id in $originals) {
        if ($id -cnotmatch '^[a-f0-9]{64}$') {throw 'Unexpected asset name.'}
        $asset = "config/canvases/assets/$id"
        $left = Get-FileHash -LiteralPath (Join-Path $profilePath $asset)
        $right = Get-FileHash -LiteralPath (Join-Path $destination $asset)
        if ($left.Hash -ne $right.Hash) {throw "Changed clipboard bytes for $id"}
    }
    $undone = Invoke-CanvasTransfer $destination $count 'undo' @('undo', $blank.id)
    $redone = Invoke-CanvasTransfer $destination $count 'redo' @('redo', $blank.id)
    if ($undone.elements -ne 0 -or $redone.elements -ne $count -or $redone.revision.scene -ne 1) {
        throw 'Undo and redo did not restore the same paste.'
    }
    Write-Host "Verified original bytes, new element IDs, undo and redo for $title in a separate library."
}
if ($StaticExports) {
    $staticFiles | Export-Csv -LiteralPath (Join-Path $root 'exports.csv') -NoTypeInformation -NoClobber
} else {
    $null = Invoke-CanvasTransfer $profilePath 0 'add-folder' @('add-folder', $inputs)
    $total = ($sizes | Measure-Object -Sum).Sum
    $scan = Invoke-CanvasTransfer $profilePath $total 'discover' @('discover')
    if ($scan.errors.Count -or (($scan.files.elements | Sort-Object) -join ',') -ne ($sizes -join ',')) {
        throw 'Discovery missed a synthetic scene.'
    }
}
$measurements | Export-Csv -LiteralPath (Join-Path $root 'measurements.csv') -NoTypeInformation -NoClobber
$measurements
