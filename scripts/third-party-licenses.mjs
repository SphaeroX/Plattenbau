// Writes src-tauri/licenses/THIRD_PARTY_LICENSES.txt: all Rust crates and npm runtime
// packages shipped with Plattenbau, with version and license (runs before `tauri build`).
import { execFileSync } from "node:child_process";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");

const meta = JSON.parse(
  execFileSync("cargo", ["metadata", "--format-version", "1", "--locked"], {
    cwd: root,
    maxBuffer: 64 * 1024 * 1024,
  }).toString(),
);
const ours = new Set(["plattenbau-core", "plattenbau-app"]);
const crates = meta.packages
  .filter((p) => !ours.has(p.name))
  .map((p) => `${p.name} ${p.version} — ${p.license ?? "siehe Repository"} — ${p.repository ?? ""}`)
  .sort();

const pkg = JSON.parse(readFileSync(join(root, "package.json"), "utf8"));
const npm = Object.keys(pkg.dependencies ?? {})
  .map((name) => {
    const p = JSON.parse(readFileSync(join(root, "node_modules", name, "package.json"), "utf8"));
    return `${name} ${p.version} — ${p.license ?? "siehe Paket"}`;
  })
  .sort();

const text = [
  "Plattenbau – Lizenzen von Drittanbietern",
  "=========================================",
  "",
  "Plattenbau selbst steht unter der MIT-Lizenz (PLATTENBAU-LICENSE.txt).",
  "FFmpeg (gyan.dev release-full build) steht unter der GPL v3 (FFMPEG-LICENSE.txt);",
  "Quellcode: https://github.com/FFmpeg/FFmpeg – Build-Informationen in FFMPEG-README.txt.",
  "libdvdcss (CSS-Entschlüsselung, aus dem VLC-Archiv) steht unter der GPL v2 oder später",
  "(DVDCSS-LICENSE.txt); Quellcode: https://code.videolan.org/videolan/libdvdcss.",
  "libaacs und libbdplus (AACS/BD+-Entschlüsselung von Blu-rays) stehen unter der",
  "LGPL v2.1 oder später (AACS-LICENSE.txt, BDPLUS-LICENSE.txt); Quellcode:",
  "https://code.videolan.org/videolan/libaacs und https://code.videolan.org/videolan/libbdplus.",
  "Schriften (Inter, Space Grotesk, JetBrains Mono) stehen unter der SIL Open Font License 1.1.",
  "Metadaten: TMDB (This product uses the TMDB API but is not endorsed or certified by TMDB),",
  "TVmaze (CC BY-SA 4.0), Fanart.tv.",
  "",
  `Rust-Crates (${crates.length}):`,
  ...crates.map((c) => `  ${c}`),
  "",
  `npm-Pakete zur Laufzeit (${npm.length}):`,
  ...npm.map((n) => `  ${n}`),
  "",
].join("\n");

const out = join(root, "src-tauri", "licenses", "THIRD_PARTY_LICENSES.txt");
mkdirSync(dirname(out), { recursive: true });
writeFileSync(out, text);
console.log(`geschrieben: ${out} (${crates.length} Crates, ${npm.length} npm-Pakete)`);
