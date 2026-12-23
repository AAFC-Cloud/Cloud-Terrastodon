#!/usr/bin/pwsh
cargo install --path . --locked --offline
Write-Host "Now in path:"
cloud_terrastodon --version
