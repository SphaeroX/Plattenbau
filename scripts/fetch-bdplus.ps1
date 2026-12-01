<#
.SYNOPSIS
    Holt BD+-VM-Dateien und/oder Konvertierungstabellen nach %APPDATA%\bdplus.

.DESCRIPTION
    BD+ braucht zusaetzlich zu AACS entweder die VM (vm0 samt BUDA.xml) oder
    passende Konvertierungstabellen (convtab\*.bin). Beides ist Fremdmaterial und
    wird nicht mitgeliefert. Das Skript entpackt nur ZIP-Archive, prueft optional
    SHA-256, validiert den Inhalt und ergaenzt vorhandene Dateien, ohne sie zu
    loeschen.

.PARAMETER VmArchive
    URL oder lokaler Pfad zu einem ZIP mit der BD+-VM (BUDA.xml + *.svm).

.PARAMETER TableArchive
    URL oder lokaler Pfad zu einem ZIP mit *.bin-Konvertierungstabellen.

.PARAMETER Sha256
    Erwarteter SHA-256 des VM-Archivs (hex).

.PARAMETER TableSha256
    Erwarteter SHA-256 des Tabellenarchivs (hex).

.EXAMPLE
    powershell -ExecutionPolicy Bypass -File scripts/fetch-bdplus.ps1 -TableArchive .\convtab.zip -TableSha256 0123...
#>
[CmdletBinding()]
param(
    [string]$VmArchive,
    [string]$TableArchive,
    [string]$Sha256,
    [string]$TableSha256
)

$ErrorActionPreference = "Stop"
Set-StrictMode -Version Latest

if (-not $VmArchive -and -not $TableArchive) {
    throw "Mindestens -VmArchive oder -TableArchive angeben."
}
if (-not $env:APPDATA) {
    throw "Ohne APPDATA ist der BD+-Ordner nicht bestimmbar."
}

$base = Join-Path $env:APPDATA "bdplus"
New-Item -ItemType Directory -Force -Path $base | Out-Null

function Get-Archive {
    param([string]$Source, [string]$Expected, [string]$Label)
    if (-not $Source) { return $null }
    $tmp = Join-Path ([System.IO.Path]::GetTempPath()) ("plattenbau-bdplus-" + [guid]::NewGuid())
    New-Item -ItemType Directory -Force -Path $tmp | Out-Null
    $zip = Join-Path $tmp "archive.zip"
    if ($Source -match '^https?://') {
        Write-Host "Lade $Label..."
        Invoke-WebRequest -Uri $Source -OutFile $zip -UseBasicParsing
    }
    else {
        Copy-Item -LiteralPath $Source -Destination $zip
    }
    if ($Expected) {
        $actual = (Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash.ToLowerInvariant()
        if ($actual -ne $Expected.ToLowerInvariant()) {
            Remove-Item -Recurse -Force $tmp
            throw "${Label}: SHA-256 stimmt nicht (erwartet $Expected, erhalten $actual)."
        }
    }
    else {
        Write-Warning "${Label}: kein SHA-256 angegeben."
    }
    $stage = Join-Path $tmp "stage"
    Expand-Archive -LiteralPath $zip -DestinationPath $stage -Force
    return @{ Temp = $tmp; Stage = $stage }
}

function Install-Vm {
    param([string]$Stage)
    $buda = Get-ChildItem -LiteralPath $Stage -Recurse -Filter "BUDA.xml" -File | Select-Object -First 1
    if (-not $buda) { throw "VM-Archiv enthaelt keine BUDA.xml." }
    $svm = Get-ChildItem -LiteralPath $Stage -Recurse -Filter "*.svm" -File |
        Where-Object { $_.Length -gt 0 } | Select-Object -First 1
    if (-not $svm) { throw "VM-Archiv enthaelt keine nichtleere *.svm." }
    $target = Join-Path $base "vm0"
    New-Item -ItemType Directory -Force -Path $target | Out-Null
    Get-ChildItem -LiteralPath $Stage -Recurse -File | ForEach-Object {
        Copy-Item -LiteralPath $_.FullName -Destination (Join-Path $target $_.Name) -Force
    }
    Write-Host "BD+-VM nach $target installiert."
}

function Install-Tables {
    param([string]$Stage)
    $bins = Get-ChildItem -LiteralPath $Stage -Recurse -Filter "*.bin" -File
    if (-not $bins) { throw "Tabellenarchiv enthaelt keine *.bin." }
    $target = Join-Path $base "convtab"
    New-Item -ItemType Directory -Force -Path $target | Out-Null
    foreach ($f in $bins) {
        Move-Item -LiteralPath $f.FullName -Destination (Join-Path $target $f.Name) -Force
    }
    Write-Host "BD+-Tabellen nach $target installiert ($(@($bins).Count))."
}

$vm = Get-Archive -Source $VmArchive -Expected $Sha256 -Label "BD+-VM"
if ($vm) {
    try { Install-Vm -Stage $vm.Stage } finally { Remove-Item -Recurse -Force $vm.Temp }
}
$tables = Get-Archive -Source $TableArchive -Expected $TableSha256 -Label "BD+-Tabellen"
if ($tables) {
    try { Install-Tables -Stage $tables.Stage } finally { Remove-Item -Recurse -Force $tables.Temp }
}
