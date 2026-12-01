# Blu-ray-Diagnose (Task_28). Liest nur, entschlüsselt nichts.
# Aufruf: powershell -ExecutionPolicy Bypass -File scripts\bluray-diagnostics.ps1 [-Unanonymisiert]
param([switch]$Unanonymisiert)

$ErrorActionPreference = "Continue"

function Hide-User([string]$Text) {
    if ($Unanonymisiert -or [string]::IsNullOrEmpty($Text)) { return $Text }
    $t = $Text
    if ($env:APPDATA) { $t = $t.Replace($env:APPDATA, "%APPDATA%") }
    if ($env:PROGRAMDATA) { $t = $t.Replace($env:PROGRAMDATA, "%PROGRAMDATA%") }
    if ($env:USERPROFILE) {
        $t = $t.Replace($env:USERPROFILE, "%USER%")
        $t = $t.Replace((Split-Path $env:USERPROFILE -Leaf), "%USER%")
    }
    return $t
}

function Line([string]$Text) { Hide-User $Text }

$bin = Join-Path $PSScriptRoot "..\src-tauri\binaries"
$ffmpeg = Get-ChildItem (Join-Path $bin "ffmpeg*.exe") -ErrorAction SilentlyContinue |
    Select-Object -First 1 -ExpandProperty FullName
if (-not $ffmpeg) { $ffmpeg = "ffmpeg" }

Line "Plattenbau-Diagnose (Skript)"
Line "System: $([System.Environment]::OSVersion.VersionString)"
try {
    $os = Get-CimInstance Win32_OperatingSystem
    Line "Windows: $($os.Caption) $($os.Version) Build $($os.BuildNumber)"
} catch { Line "Windows: unbekannt" }

try {
    $version = & $ffmpeg -version 2>&1 | Select-Object -First 1
    Line "FFmpeg: $version ($ffmpeg)"
    $protocols = & $ffmpeg -hide_banner -protocols 2>&1 | Out-String
    Line ("libbluray-Protokoll: " + $(if ($protocols -match "bluray") { "ja" } else { "nein" }))
    Line ("dvdvideo-Protokoll: " + $(if ($protocols -match "dvdvideo") { "ja" } else { "nein" }))
} catch { Line "FFmpeg: nicht startbar" }

foreach ($name in "libaacs.dll", "libbdplus.dll", "libdvdcss-2.dll") {
    $p = Join-Path $bin $name
    if (Test-Path $p) {
        $h = (Get-FileHash -Algorithm SHA256 -Path $p).Hash.ToLower()
        Line "DLL $p | $((Get-Item $p).Length) Bytes | SHA-256 $h"
    } else {
        Line "DLL ${name}: fehlt"
    }
}

$keydb = Join-Path $env:APPDATA "aacs\KEYDB.cfg"
if (Test-Path $keydb) {
    $text = Get-Content -Raw $keydb
    $entries = ([regex]::Matches($text, "(?m)^\s*0x[0-9a-fA-F]{40}\s*=")).Count
    $vuk = ([regex]::Matches($text, "\|\s*V\s*\|\s*0x[0-9a-fA-F]{32}")).Count
    $age = [int]((Get-Date) - (Get-Item $keydb).LastWriteTime).TotalDays
    Line "KEYDB $keydb | Einträge: $entries | mit VUK: $vuk | Alter: $age Tage"
} else {
    Line "KEYDB: keine gefunden"
}

$vm = Join-Path $env:APPDATA "bdplus\vm0\BUDA.xml"
$tables = @(Get-ChildItem (Join-Path $env:APPDATA "bdplus\convtab") -Filter *.bin -ErrorAction SilentlyContinue).Count
Line ("BD+ VM: " + $(if (Test-Path $vm) { "bereit" } else { "fehlt" }) + " | Tabellen: $tables")

$drives = @(Get-CimInstance Win32_CDROMDrive -ErrorAction SilentlyContinue)
if ($drives.Count -gt 0) {
    foreach ($d in $drives) { Line "Laufwerk: $($d.Model) ($($d.Drive), $($d.InterfaceType))" }
} else {
    Line "Laufwerk: kein optisches Laufwerk gefunden"
}

$makemkv = Get-Command makemkvcon.exe -ErrorAction SilentlyContinue
if ($makemkv) {
    $mv = & $makemkv.Source --version 2>&1 | Select-Object -First 1
    Line "MakeMKV: $mv"
} else {
    Line "MakeMKV: nicht im PATH"
}

Line "Hinweis: Disc-IDs sind keine Schlüssel und bleiben stehen; Schlüssel werden nicht gelesen."
if (-not $Unanonymisiert) { Line "Anonymisiert: Benutzerpfade ersetzt." } else { Line "Nicht anonymisiert: enthält Benutzerpfade." }
