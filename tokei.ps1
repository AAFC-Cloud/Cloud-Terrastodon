$repo_root = $PSScriptRoot
$crates = Get-ChildItem -Directory .\crates\
$data = @()
foreach ($crate in $crates) {
    $tokei_output = tokei $crate.FullName --output json | ConvertFrom-Json
    $data += [PSCustomObject]@{
        Crate = $crate.Name
        Tokei = $tokei_output.rust.code
    }
}

$data | Sort-Object -Property Tokei -Descending | Format-Table -AutoSize