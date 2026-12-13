# Run from Windows PowerShell 7 with the configured CT build toolchain.
# Only execute artifacts just built from this workspace. The two packaged
# companion apps are read as data by the offline notebook test.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Companions,
    [Parameter(Mandatory)][string]$Scratch,
    [string]$BuiltHost
)

$ErrorActionPreference = 'Stop'
if (-not $IsWindows) { throw 'The packaging tests require Windows.' }
$companionsRoot = (Resolve-Path -LiteralPath $Companions).Path
$run = Join-Path ([IO.Path]::GetFullPath($Scratch)) ("ctmp-" + [guid]::NewGuid())
$null = New-Item -ItemType Directory -Path $run
$previous = @{}
foreach ($name in 'CTMP_HOME','CTMP_COMPANIONS','CTMP_STAGED','CTMP_HOST','CLOUD_TERRASTODON_PROFILE','CTMP_TEST_LAUNCH_MARKER','CTMP_CHILD_TEST') {
    $previous[$name] = [Environment]::GetEnvironmentVariable($name, 'Process')
}
function Invoke-CtmpCargo {
    & cargo @args
    if ($LASTEXITCODE -ne 0) { throw "cargo $args failed ($LASTEXITCODE)" }
}
Push-Location (Join-Path $PSScriptRoot '..')
try {
    $env:CLOUD_TERRASTODON_PROFILE = Join-Path $run 'profile'
    $env:CTMP_HOME = Join-Path $run 'mods'
    $env:CTMP_CHILD_TEST = $null
    $env:CTMP_TEST_LAUNCH_MARKER = $null
    $env:CTMP_STAGED = $run
    $env:CTMP_COMPANIONS = $companionsRoot
    foreach ($name in 'teamy-transcriber','teamy-tts') {
        $source = Join-Path $companionsRoot $name
        if (-not (Test-Path -LiteralPath (Join-Path $source "$name.exe") -PathType Leaf)) {
            throw "Expected a packaged $name.exe and its adjacent DLLs at $source"
        }
    }
    $metadata = Invoke-CtmpCargo metadata --format-version 1 --locked --offline --no-deps | ConvertFrom-Json
    $bin = Join-Path $metadata.target_directory 'debug'
    if ($BuiltHost) {
        $env:CTMP_HOST = (Resolve-Path -LiteralPath $BuiltHost).Path
    } else {
        $env:CTMP_HOST = Join-Path $bin 'cloud_terrastodon.exe'
        Invoke-CtmpCargo build --locked --offline --bin cloud_terrastodon
    }
    Invoke-CtmpCargo build --locked --offline -p cloud_terrastodon_ctmp --bin ctmp-package --example rain_gauge
    Invoke-CtmpCargo build --locked --offline -p cloud_terrastodon_ctmp_vox --example status_provider
    foreach ($example in 'rain_gauge','status_provider') {
        $file = Join-Path $run ($example.Replace('_','-') + '.exe')
        Copy-Item -LiteralPath (Join-Path $bin "examples/$example.exe") -Destination $file
        & (Join-Path $PSScriptRoot 'package-ctmp.ps1') -Executable $file -Packager (Join-Path $bin 'ctmp-package.exe')
    }
    Invoke-CtmpCargo test --locked --offline -p cloud_terrastodon_ctmp --test contracts
    Invoke-CtmpCargo test --locked --offline -p cloud_terrastodon_mods --test lifecycle
    Invoke-CtmpCargo test --locked --offline -p cloud_terrastodon_entrypoint --lib all_contract_registrations_resolve_a_registered_thing
    Invoke-CtmpCargo test --locked --offline -p cloud_terrastodon_entrypoint --test mod_admission '--' --include-ignored
    Invoke-CtmpCargo test --locked --offline -p cloud_terrastodon_ui_egui --lib '--' mods_page_ operation_page_address_round_trip search_replaces_the_address_and_escape_clears_the_query
    Invoke-CtmpCargo test --locked --offline -p cloud_terrastodon_shell --lib '--' help_ refuses_to_run_the_prefix_when_shape_cannot_be_planned_from_the_types parses_bare_and_ct_prefixed_commands catalogue_reflects_aliases_and_requires_explicit_registration
    Write-Host "CTMP checks passed. Isolated fixture directory: $run"
} finally {
    Pop-Location
    foreach ($entry in $previous.GetEnumerator()) {
        [Environment]::SetEnvironmentVariable($entry.Key, $entry.Value, 'Process')
    }
}
