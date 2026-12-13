$ErrorActionPreference = "Stop"

$rustc = "rustc"
$candidate = Join-Path $env:USERPROFILE ".cargo\bin\rustc.exe"
if (Test-Path $candidate) { $rustc = $candidate }

$src = Join-Path $PSScriptRoot "os_tkmonitor.rs"
$out = Join-Path $PSScriptRoot "os_tkmonitor.exe"

& $rustc --edition 2021 -O -C panic=abort -C lto=fat -C codegen-units=1 `
    -C strip=symbols -C debuginfo=0 -C target-feature=+crt-static `
    $src -o $out

if ($LASTEXITCODE -ne 0) { throw "rustc failed with exit code $LASTEXITCODE" }

$size = [math]::Round((Get-Item $out).Length / 1KB)
Write-Host "Built $out ($size KB)"
