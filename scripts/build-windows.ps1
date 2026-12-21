# Build CleanNet on Windows. Use -Bundle to also produce an NSIS installer.
param(
    [switch]$Bundle
)

$ErrorActionPreference = "Stop"
Set-Location (Join-Path $PSScriptRoot "..")

if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    throw "cargo was not found. Install Rust from https://rustup.rs and retry."
}

if ($Bundle) {
    if (-not (Get-Command cargo-packager -ErrorAction SilentlyContinue)) {
        Write-Host "Installing cargo-packager (one-time)..."
        cargo install cargo-packager --locked
    }
    cargo build --release
    if ($LASTEXITCODE -ne 0) { throw "cargo build failed" }
    cargo packager --release --formats nsis
    Write-Host "Bundles are in target\release\bundle\."
} else {
    cargo build --release
    Write-Host "Built target\release\cleannet.exe"
}
