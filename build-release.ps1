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

Write-Host '==> Building release binaries...' -ForegroundColor Cyan
cargo build --release --workspace
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

$distDir = Join-Path $repoRoot 'dist'
New-Item -ItemType Directory -Force -Path $distDir | Out-Null

$cliExe = Join-Path $distDir 'why-slow.exe'
$guiExe = Join-Path $distDir 'why-slow-gui.exe'
$zipPath = Join-Path $distDir 'why-slow-windows-x64.zip'

Copy-Item -Force (Join-Path $repoRoot 'target\release\why-slow.exe') $cliExe
Copy-Item -Force (Join-Path $repoRoot 'target\release\why-slow-gui.exe') $guiExe

Compress-Archive -Path @($guiExe, $cliExe, (Join-Path $repoRoot 'README.md'), (Join-Path $repoRoot 'LICENSE')) -DestinationPath $zipPath -Force

$sums = @($cliExe, $guiExe, $zipPath) | Sort-Object | ForEach-Object {
    $name = Split-Path -Leaf $_
    $hash = (Get-FileHash -Algorithm SHA256 -Path $_).Hash.ToLowerInvariant()
    "$hash  $name"
}
$sumsPath = Join-Path $distDir 'SHA256SUMS.txt'
$sums | Set-Content -Encoding Ascii $sumsPath

Write-Host '==> Release bundle & checksums ready in dist\:' -ForegroundColor Green
Get-ChildItem $distDir | Where-Object { $_.Extension -in '.exe', '.zip' } | ForEach-Object {
    $mb = [math]::Round($_.Length / 1MB, 2)
    Write-Host ("  {0,-28} {1,6:N2} MB  ({2} bytes)" -f $_.Name, $mb, $_.Length)
}
Write-Host '  SHA256SUMS.txt:'
Get-Content $sumsPath | ForEach-Object { Write-Host "    $_" }
