<#
  Lädt die FFmpeg-Windows-Build (gyan.dev, release-full, GPL) und legt ffmpeg/ffprobe
  als Tauri-Sidecar nach src-tauri/binaries/ ab. Prüft die SHA-256-Prüfsumme.
  Holt zusätzlich libdvdcss-2.dll (CSS-Entschlüsselung, GPL-2.0+) aus dem
  MSYS2-Paket; ebenfalls SHA-256-geprüft.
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
# libdvdcss (CSS-Entschlüsselung) stammt aus dem MSYS2-Paket (mingw-w64, x86_64,
# nur System-DLLs als Abhängigkeiten, funktioniert mit dem MSVC-FFmpeg).
# Version und Prüfsumme sind festgelegt; beim Aktualisieren beides anpassen.
$dvdVersion = "1.6.0"
$dvdUrl = "https://repo.msys2.org/mingw/mingw64/mingw-w64-x86_64-libdvdcss-${dvdVersion}-1-any.pkg.tar.zst"
$dvdSha256 = "4da342651d123796030d8b3a1c729992c3944658a3272660381fda8304051d4a"

New-Item -ItemType Directory -Force $tmp, $bin | Out-Null
$archive = Join-Path $tmp "ffmpeg-release-full.7z"
Invoke-WebRequest $url -OutFile $archive
$expected = ((Invoke-RestMethod "$url.sha256").Trim() -split '\s+')[0].ToLower()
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

# libdvdcss-DLL für CSS-geschützte DVDs (libdvdread lädt sie aus dem FFmpeg-Ordner).
$dvdArchive = Join-Path $tmp "libdvdcss.pkg.tar.zst"
Invoke-WebRequest $dvdUrl -OutFile $dvdArchive
$dvdActual = (Get-FileHash $dvdArchive -Algorithm SHA256).Hash.ToLower()
if ($dvdSha256 -ne $dvdActual) { throw "libdvdcss-Prüfsumme stimmt nicht: $dvdActual statt $dvdSha256" }
$dvdOut = Join-Path $tmp "libdvdcss"
Remove-Item -Recurse -Force $dvdOut -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $dvdOut | Out-Null
& "$env:SystemRoot\System32\tar.exe" -xf $dvdArchive -C $dvdOut
$dll = Join-Path $dvdOut "mingw64\bin\libdvdcss-2.dll"
if (-not (Test-Path $dll)) { throw "libdvdcss-2.dll im MSYS2-Paket nicht gefunden" }
Copy-Item $dll (Join-Path $bin "libdvdcss-2.dll") -Force

$license = Join-Path $bin "DVDCSS-LICENSE.txt"
@"
libdvdcss – CSS-Entschlüsselung für DVDs
=======================================

Aus dem MSYS2-Paket mingw-w64-x86_64-libdvdcss ${dvdVersion}:
$dvdUrl
SHA-256: $dvdSha256

libdvdcss steht unter der GNU General Public License, Version 2 oder später.
Quellcode: https://code.videolan.org/videolan/libdvdcss
Die vollständige Lizenz folgt.

"@ | Set-Content -Path $license -Encoding utf8
Get-Content (Join-Path $dvdOut "mingw64\share\licenses\libdvdcss\COPYING") | Add-Content -Path $license -Encoding utf8

& (Join-Path $bin "ffmpeg-$triple.exe") -hide_banner -version | Select-Object -First 1
