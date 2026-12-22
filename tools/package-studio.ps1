# Build and package AutoBookForge Studio (Windows x64 desktop app, Tauri v2).
# Usage: powershell -NoProfile -ExecutionPolicy Bypass -File tools\package-studio.ps1 [-SkipBuild] [-OutDir <dir>] [-NoZip]
#   cargo and a Windows toolchain (GNU or MSVC) must be on PATH; prepend them via $env:PATH before calling.
#   Steps: frontend build -> touch main.rs (cargo does not track studio\dist) -> cargo build --release
#          -> collect exe + WebView2Loader.dll -> normalize integrity label -> zip.
# NOTE: keep this file ASCII-only (Windows PowerShell 5.1 reads BOM-less files as ANSI).
param(
  [switch]$SkipBuild,
  [string]$OutDir = '',
  [switch]$NoZip
)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$studio = Join-Path $root 'studio'
$tauri = Join-Path $studio 'src-tauri'
$binDir = Join-Path $tauri 'target\release'
$exeName = 'autobookforge-studio.exe'

if (-not $OutDir) { $OutDir = Join-Path $root 'dist' }

if (-not $SkipBuild) {
  Push-Location $studio
  try {
    Write-Output '== npm run build'
    & npm run build
    if ($LASTEXITCODE -ne 0) { throw "npm run build failed ($LASTEXITCODE)" }
  } finally { Pop-Location }

  Push-Location $tauri
  try {
    # Frontend assets are embedded by a proc macro at compile time; bump the crate source so cargo re-embeds them.
    (Get-Item (Join-Path $tauri 'src\main.rs')).LastWriteTime = Get-Date
    Write-Output '== cargo build --release'
    & cargo build --release
    if ($LASTEXITCODE -ne 0) { throw "cargo build failed ($LASTEXITCODE)" }
  } finally { Pop-Location }
}

$exe = Join-Path $binDir $exeName
$loader = Join-Path $binDir 'WebView2Loader.dll'
foreach ($f in $exe, $loader) { if (-not (Test-Path $f)) { throw "missing build output: $f (run without -SkipBuild)" } }

$config = Get-Content (Join-Path $tauri 'tauri.conf.json') -Raw | ConvertFrom-Json
$version = $config.version
$pkgName = 'AutoBookForge-Studio-{0}-win-x64' -f $version
$pkg = Join-Path $OutDir $pkgName
if (Test-Path $pkg) { Remove-Item $pkg -Recurse -Force }
New-Item -ItemType Directory -Force -Path $pkg | Out-Null
Copy-Item $exe, $loader -Destination $pkg
Copy-Item (Join-Path $PSScriptRoot 'studio-package-readme.txt') -Destination (Join-Path $pkg 'README.txt')

# A Low integrity label inherited from the build directory makes the app start at Low integrity,
# where WebView2 cannot initialize. Give the packaged files an explicit Medium label.
foreach ($f in Get-ChildItem $pkg -File) {
  $acl = (& icacls.exe $f.FullName) -join ' '
  if ($acl -match 'Low Mandatory Level') {
    & icacls.exe $f.FullName '/setintegritylevel' 'M' | Out-Null
    $acl = (& icacls.exe $f.FullName) -join ' '
    if ($acl -match 'Low Mandatory Level') { Write-Output ("WARN {0} still carries a Low integrity label" -f $f.Name) }
    else { Write-Output ("relabeled {0} -> Medium integrity" -f $f.Name) }
  }
}

$zip = "$pkg.zip"
if (-not $NoZip) {
  if (Test-Path $zip) { Remove-Item $zip -Force }
  Compress-Archive -Path $pkg -DestinationPath $zip -Force
}

Write-Output ''
Write-Output ("package : {0}" -f $pkg)
Get-ChildItem $pkg -File | ForEach-Object { Write-Output ("  {0,-32} {1,10:N0} bytes" -f $_.Name, $_.Length) }
if (-not $NoZip) { Write-Output ("archive : {0} ({1:N0} bytes)" -f $zip, (Get-Item $zip).Length) }
