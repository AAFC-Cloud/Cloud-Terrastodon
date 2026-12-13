# Package only the just-built executable. Never use this on a candidate supplied
# to "mod add". The builder runs the application to export its linked registry.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Executable,
    [AllowEmptyCollection()][string[]]$Dependencies = @(),
    [string]$Packager
)

$ErrorActionPreference = 'Stop'
if (-not $Packager) {
    $manifest = Join-Path $PSScriptRoot '../crates/ctmp/Cargo.toml'
    $metadata = & cargo metadata --locked --offline --no-deps --manifest-path $manifest --format-version 1 | ConvertFrom-Json
    if ($LASTEXITCODE -ne 0) { throw 'Cannot resolve CTMP build directory.' }
    & cargo build --manifest-path $manifest --locked --offline --bin ctmp-package
    if ($LASTEXITCODE -ne 0) { throw 'Could not build ctmp-package.' }
    $Packager = Join-Path $metadata.target_directory 'debug/ctmp-package.exe'
}
$directory = Split-Path $Executable -Parent
$staging = Join-Path $directory ("ctmp-{0}.exe" -f [guid]::NewGuid())
# Cargo may hard-link the program into its build cache. Resource updates
# must never change the linked original.
[IO.File]::Copy($Executable, $staging, $false)
& $Packager $staging @Dependencies
if ($LASTEXITCODE -ne 0) { throw "CTMP packaging failed for $staging." }
[IO.File]::Move($staging, $Executable, $true)
