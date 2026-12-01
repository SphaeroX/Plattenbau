<#
  Lädt die Windows-Builds von libaacs und libbdplus (KnugiHK, LGPL, x64) und legt
  libaacs.dll, libbdplus.dll sowie die Lizenztexte nach src-tauri/binaries/ ab.
  Prüft die SHA-256-Prüfsumme des Archivs vor dem Entpacken und die PE-Klasse.
  Aufruf:  powershell -ExecutionPolicy Bypass -File scripts/fetch-bluray.ps1
#>
$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"
$root = Split-Path -Parent $PSScriptRoot
$bin = Join-Path $root "src-tauri\binaries"
$tmp = Join-Path ([System.IO.Path]::GetTempPath()) "plattenbau-bluray"

# Version und Prüfsumme sind festgelegt; beim Aktualisieren beides anpassen.
$release = "0.12.0-0.2.0-20260715"
$url = "https://github.com/KnugiHK/libaacs-libbdplus-windows/releases/download/$release/libaacs_libbdplus.zip"
$sha256 = "99d5711aa8a221ecefdaa0158845a5ef5f4bf2d167d33b8f1bc9991328a71401"

New-Item -ItemType Directory -Force $tmp, $bin | Out-Null
$archive = Join-Path $tmp "libaacs-libbdplus.zip"
Invoke-WebRequest $url -OutFile $archive
$actual = (Get-FileHash $archive -Algorithm SHA256).Hash.ToLower()
if ($actual -ne $sha256) { throw "Prüfsumme stimmt nicht: $actual statt $sha256" }

$out = Join-Path $tmp "x"
Remove-Item -Recurse -Force $out -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $out | Out-Null
& "$env:SystemRoot\System32\tar.exe" -xf $archive -C $out

# Das Archiv enthält winx86/winx64/winarm64; nur die x64-Ablage ist relevant.
$arch = Join-Path $out "winx64"
if (-not (Test-Path $arch)) { throw "winx64 im Archiv nicht gefunden" }

function Find-File([string]$name) {
  Get-ChildItem $arch -Recurse -File -Filter $name | Select-Object -First 1
}

function Find-Root([string]$name) {
  Get-ChildItem $out -File -Filter $name | Select-Object -First 1
}

function Test-Pe64([string]$path) {
  $bytes = [System.IO.File]::ReadAllBytes($path)
  $pe = [BitConverter]::ToInt32($bytes, 0x3C)
  if ([BitConverter]::ToUInt32($bytes, $pe) -ne 0x00004550) { throw "$path ist keine PE-Datei" }
  $machine = [BitConverter]::ToUInt16($bytes, $pe + 4)
  if ($machine -ne 0x8664) { throw "$path ist nicht x64 (Maschine 0x$($machine.ToString('X4')))" }
}

foreach ($name in @("libaacs.dll", "libbdplus.dll")) {
  $file = Find-File $name
  if (-not $file) { throw "$name im Archiv nicht gefunden" }
  Test-Pe64 $file.FullName
  Copy-Item $file.FullName (Join-Path $bin $name) -Force
}

function Write-License([string]$target, [string]$library) {
  $license = Join-Path $bin $target
  @"
$library – Blu-ray-Entschlüsselung
=================================

Aus dem KnugiHK-Release ${release}:
$url
SHA-256: $sha256
Quellcode: https://code.videolan.org/videolan/$library

$library steht unter der GNU Lesser General Public License, Version 2.1 oder
später. Das Archiv enthält zusätzlich einen GPLv3-Lizenztext für die
unverändert weitergegebenen Binärdateien; beide Texte gehören dazu.
Die vollständige Lizenz des Archivs folgt.
"@ | Set-Content -Path $license -Encoding utf8
  $source = Find-Root "LICENSE"
  if ($source) { Get-Content $source.FullName | Add-Content -Path $license -Encoding utf8 }
}

Write-License "AACS-LICENSE.txt" "libaacs"
Write-License "BDPLUS-LICENSE.txt" "libbdplus"

$info = Find-File "aacs_info.exe"
if ($info) {
  & $info.FullName -v | Select-Object -First 3
  # Nur eine Ladeprüfung: ohne Disc kann aacs_info mit einem Fehlercode enden. Der darf
  # den Aufrufer (CI beendet den Schritt mit dem letzten Exitcode) nicht scheitern lassen.
  $global:LASTEXITCODE = 0
} else {
  "aacs_info.exe nicht im Archiv – Ladeprüfung übersprungen."
}

Get-ChildItem $bin -Filter "lib*.dll" | Select-Object Name, Length
