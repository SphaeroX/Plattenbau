<#
  Holt die Community-Schlüsseldatenbank (FindVUK) und legt sie als
  %APPDATA%\aacs\KEYDB.cfg ab. Atomar über .part, alte Datei bleibt als .bak.
  Keine Schlüssel werden ausgegeben, nur Zählwerte.
  Aufruf:  powershell -ExecutionPolicy Bypass -File scripts/fetch-keydb.ps1 [-IfStaleDays 14]
#>
param([int]$IfStaleDays = 0)
$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"

$sources = @(
  "https://fvonline-db.bplaced.net/fv_download.php?lang=eng",
  "https://fvonline-db.bplaced.net/fv_download.php?lang=deu",
  "https://bluray.beandog.org/findvuk"
)
$aacs = Join-Path $env:APPDATA "aacs"
$target = Join-Path $aacs "KEYDB.cfg"
$tmp = Join-Path ([System.IO.Path]::GetTempPath()) "plattenbau-keydb"

if ($IfStaleDays -gt 0 -and (Test-Path $target)) {
  $age = (Get-Date) - (Get-Item $target).LastWriteTime
  if ($age.TotalDays -lt $IfStaleDays) {
    "KEYDB ist aktuell ($([math]::Round($age.TotalDays, 1)) Tage alt) – kein Download."
    exit 0
  }
}

New-Item -ItemType Directory -Force $aacs, $tmp | Out-Null
$zip = Join-Path $tmp "keydb.zip"
$downloaded = $false
foreach ($url in $sources) {
  for ($attempt = 1; $attempt -le 3; $attempt++) {
    try {
      Invoke-WebRequest $url -OutFile $zip -TimeoutSec 60
      $downloaded = $true
      break
    } catch {
      "Versuch $attempt für $url fehlgeschlagen: $($_.Exception.Message)"
      Start-Sleep -Seconds (2 * $attempt)
    }
  }
  if ($downloaded) { break }
}
if (-not $downloaded) {
  throw "Keine Quelle erreichbar – die vorhandene KEYDB bleibt unverändert."
}

$unzip = Join-Path $tmp "x"
Remove-Item -Recurse -Force $unzip -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $unzip | Out-Null
& "$env:SystemRoot\System32\tar.exe" -xf $zip -C $unzip
$cfg = Get-ChildItem $unzip -Recurse -File -Filter "KEYDB.cfg" | Select-Object -First 1
if (-not $cfg) { throw "Im Download steckt keine KEYDB.cfg" }

$entries = (Select-String -Path $cfg.FullName -Pattern "^\s*(0x)?[0-9a-fA-F]{40}\s*=" -AllMatches).Count
if ($entries -eq 0) { throw "KEYDB enthält keine gültigen Zeilen" }

$part = "$target.part"
Copy-Item $cfg.FullName $part -Force
if (Test-Path $target) { Copy-Item $target "$target.bak" -Force }
Move-Item $part $target -Force

"KEYDB aktualisiert: $entries Einträge, $(Get-Date -Format 'yyyy-MM-dd')."
