<#
  Lädt die FFmpeg-Windows-Build (gyan.dev, release-full, GPL) und legt ffmpeg/ffprobe
  als Tauri-Sidecar nach src-tauri/binaries/ ab. Prüft die SHA-256-Prüfsumme.
  Aufruf:  powershell -ExecutionPolicy Bypass -File scripts/fetch-ffmpeg.ps1
#>
$ErrorActionPreference = "Stop"
# Fortschrittsbalken macht Invoke-WebRequest in Windows PowerShell extrem langsam.
$ProgressPreference = "SilentlyContinue"
$root = Split-Path -Parent $PSScriptRoot
$bin = Join-Path $root "src-tauri\binaries"
$tmp = Join-Path ([System.IO.Path]::GetTempPath()) "plattenbau-ffmpeg"
$url = "https://www.gyan.dev/ffmpeg/builds/ffmpeg-release-full.7z"
$triple = "x86_64-pc-windows-msvc"

New-Item -ItemType Directory -Force $tmp, $bin | Out-Null
$archive = Join-Path $tmp "ffmpeg-release-full.7z"
Invoke-WebRequest $url -OutFile $archive
$expected = ((Invoke-WebRequest "$url.sha256").Content.Trim() -split '\s+')[0].ToLower()
$actual = (Get-FileHash $archive -Algorithm SHA256).Hash.ToLower()
if ($expected -ne $actual) { throw "Prüfsumme stimmt nicht: $actual statt $expected" }

$out = Join-Path $tmp "x"
Remove-Item -Recurse -Force $out -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $out | Out-Null
& "$env:SystemRoot\System32\tar.exe" -xf $archive -C $out
$build = Get-ChildItem $out -Directory | Select-Object -First 1

Copy-Item (Join-Path $build.FullName "bin\ffmpeg.exe") (Join-Path $bin "ffmpeg-$triple.exe") -Force
Copy-Item (Join-Path $build.FullName "bin\ffprobe.exe") (Join-Path $bin "ffprobe-$triple.exe") -Force
Copy-Item (Join-Path $build.FullName "LICENSE") (Join-Path $bin "FFMPEG-LICENSE.txt") -Force
Copy-Item (Join-Path $build.FullName "README.txt") (Join-Path $bin "FFMPEG-README.txt") -Force
& (Join-Path $bin "ffmpeg-$triple.exe") -hide_banner -version | Select-Object -First 1
