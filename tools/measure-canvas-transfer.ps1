# Compare portable transfer with reopening managed scenes in real CT processes.
# First create a synthetic review profile with review-canvas.ps1 -ImageBenchmark.
[CmdletBinding()]
param(
    [Parameter(Mandatory)] [string] $ReviewRoot,
    [string] $Executable = (Join-Path $PSScriptRoot '../target/debug/cloud_terrastodon.exe'),
    [string] $FixtureRoot = (Join-Path ([IO.Path]::GetTempPath()) ("ct-canvas-transfer-" + [guid]::NewGuid()))
)

$ErrorActionPreference = 'Stop'
$Executable = (Resolve-Path -LiteralPath $Executable).Path
$source = (Resolve-Path -LiteralPath (Join-Path $ReviewRoot 'profile')).Path
if (Test-Path -LiteralPath $FixtureRoot) {throw 'Choose a new fixture directory.'}
$root = (New-Item -ItemType Directory -Path $FixtureRoot).FullName
$profilePath = Join-Path $root 'profile'
$inputs = (New-Item -ItemType Directory -Path (Join-Path $root 'inputs')).FullName
$measurements = [Collections.Generic.List[object]]::new()

function Invoke-CanvasTransfer {
    param([string] $ProfilePath, [int] $Images, [string] $Operation, [string[]] $Arguments)
    $info = [Diagnostics.ProcessStartInfo]::new($Executable)
    $info.UseShellExecute = $false
    $info.CreateNoWindow = $true
    $info.WindowStyle = 'Hidden'
    $info.RedirectStandardOutput = $true
    $info.RedirectStandardError = $true
    $info.Environment['CLOUD_TERRASTODON_PROFILE'] = $ProfilePath
    $info.Environment['CTMP_HOME'] = Join-Path $root 'mods'
    foreach ($arg in (@('--output-format', 'json', 'excalidraw') + $Arguments)) {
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
        $stdout | ConvertFrom-Json
    } finally {
        $process.Dispose()
    }
}

Write-Host "Synthetic transfer directory $root"
$catalog = Invoke-CanvasTransfer $source 0 'list' @('list')
if ($catalog.errors.Count -or $catalog.documents.Count -ne 3) {throw 'Use a clean 4K review fixture.'}
foreach ($count in 1,16,64) {
    $title = if ($count -eq 1) {'1 screenshot'} else {"$count screenshots"}
    $rows = @($catalog.documents | Where-Object {
        $_.elements -eq $count -and $_.title -eq $title -and $_.revision.change -eq 'Paste fixture' -and !$_.source
    })
    if ($rows.Count -ne 1) {throw "Missing synthetic drawing $title"}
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
$null = Invoke-CanvasTransfer $profilePath 0 'add-folder' @('add-folder', $inputs)
$scan = Invoke-CanvasTransfer $profilePath 81 'discover' @('discover')
if ($scan.errors.Count -or (($scan.files.elements | Sort-Object) -join ',') -ne '1,16,64') {
    throw 'Discovery missed a synthetic scene.'
}
$measurements | Export-Csv -LiteralPath (Join-Path $root 'measurements.csv') -NoTypeInformation -NoClobber
$measurements
