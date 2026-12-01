<#
  Prüft das Ergebnis von `npm run tauri build`:
  Installer vorhanden, FFmpeg/ffprobe, libdvdcss und Lizenzdateien neben der Release-Exe.
  Aufruf:  powershell -ExecutionPolicy Bypass -File scripts/verify-bundle.ps1
  Exit-Code 0 = alles da, 1 = etwas fehlt.
#>
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$release = Join-Path $root "target\release"
$missing = @()

$installer = Get-ChildItem (Join-Path $release "bundle\nsis") -Filter "*.exe" -ErrorAction SilentlyContinue | Sort-Object LastWriteTime -Descending | Select-Object -First 1
if (-not $installer) { $missing += "NSIS-Installer (target\release\bundle\nsis\*.exe)" }
else { "Installer: $($installer.FullName) ($([math]::Round($installer.Length / 1MB, 1)) MB)" }

foreach ($f in @("plattenbau-app.exe", "ffmpeg.exe", "ffprobe.exe", "libdvdcss-2.dll", "libaacs.dll", "libbdplus.dll")) {
  $p = Join-Path $release $f
  if (Test-Path $p) { "ok: $f" } else { $missing += $f }
}
foreach ($f in @("PLATTENBAU-LICENSE.txt", "FFMPEG-LICENSE.txt", "FFMPEG-README.txt", "DVDCSS-LICENSE.txt", "AACS-LICENSE.txt", "BDPLUS-LICENSE.txt", "THIRD_PARTY_LICENSES.txt")) {
  $p = Join-Path $release "licenses\$f"
  if (Test-Path $p) { "ok: licenses\$f" } else { $missing += "licenses\$f" }
}

if ($missing.Count -gt 0) {
  "FEHLT: " + ($missing -join ", ")
  exit 1
}
"Bundle vollständig."
exit 0
