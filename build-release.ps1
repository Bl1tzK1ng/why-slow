$ErrorActionPreference = 'Stop'

$cargoBin = Join-Path $env:USERPROFILE '.cargo\bin'
if (Test-Path $cargoBin) {
    $env:PATH = "$cargoBin;$env:PATH"
}

$repoRoot = Split-Path -Parent $MyInvocation.MyCommand.Path
Set-Location $repoRoot

Write-Host '==> Running workspace unit tests...' -ForegroundColor Cyan
cargo test --workspace
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-Host '==> Building optimized release binaries...' -ForegroundColor Cyan
cargo build --release --workspace
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

$distDir = Join-Path $repoRoot 'dist'
New-Item -ItemType Directory -Force -Path $distDir | Out-Null

Copy-Item -Force (Join-Path $repoRoot 'target\release\why-slow.exe') (Join-Path $distDir 'why-slow.exe')
Copy-Item -Force (Join-Path $repoRoot 'target\release\why-slow-gui.exe') (Join-Path $distDir 'why-slow-gui.exe')

$sums = Get-ChildItem $distDir -Filter '*.exe' | Sort-Object Name | ForEach-Object {
    $hash = (Get-FileHash -Algorithm SHA256 -Path $_.FullName).Hash.ToLowerInvariant()
    "$hash  $($_.Name)"
}
$sumsPath = Join-Path $distDir 'SHA256SUMS.txt'
$sums | Set-Content -Encoding Ascii $sumsPath

Write-Host '==> Release binaries & checksums ready in dist\:' -ForegroundColor Green
Get-ChildItem $distDir -Filter '*.exe' | ForEach-Object {
    $mb = [math]::Round($_.Length / 1MB, 2)
    Write-Host ("  {0,-18} {1,6:N2} MB  ({2} bytes)" -f $_.Name, $mb, $_.Length)
}
Write-Host '  SHA256SUMS.txt:'
Get-Content $sumsPath | ForEach-Object { Write-Host "    $_" }
