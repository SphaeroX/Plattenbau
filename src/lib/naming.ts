import type { NamingConfig } from "./types";

/** Mirror of `plattenbau_core::naming::PLACEHOLDERS`. */
export const PLACEHOLDERS = [
  "{serie}",
  "{jahr}",
  "{staffel}",
  "{staffel:02}",
  "{episode}",
  "{episode:02}",
  "{titel}",
];

const pad = (n: number) => String(n).padStart(2, "0");

/** Mirror of `naming::render_template` for the live preview (the core stays authoritative). */
export function renderTemplate(
  t: string,
  v: { show: string; year: number | null; season: number; episodes: number[]; title: string },
): string {
  const first = v.episodes[0] ?? 0;
  const last = v.episodes[v.episodes.length - 1] ?? first;
  const ep02 =
    v.episodes.length === 0
      ? ""
      : v.episodes.length === 1
        ? pad(first)
        : `${pad(first)}-E${pad(last)}`;
  let s = t
    .replaceAll("{serie}", v.show)
    .replaceAll("{jahr}", v.year !== null ? String(v.year) : "")
    .replaceAll("{staffel:02}", pad(v.season))
    .replaceAll("{staffel}", String(v.season))
    .replaceAll("{episode:02}", ep02)
    .replaceAll("{episode}", String(first))
    .replaceAll("{titel}", v.title);
  s = s.replaceAll(" ()", "").replaceAll("()", "");
  s = s.split(/\s+/).filter(Boolean).join(" ").trim();
  while (s.endsWith(" -") || s.endsWith("-")) s = s.replace(/-+$/, "").trimEnd();
  return s.replace(/^- /, "");
}

/** Mirror of `naming::validate_template`: `null` = ok. */
export function templateError(t: string): string | null {
  if (!t.trim()) return "Die Vorlage ist leer.";
  for (const m of t.matchAll(/\{[^}]*\}?/g)) {
    if (!m[0].endsWith("}")) return "Eine geschweifte Klammer ist nicht geschlossen.";
    if (!PLACEHOLDERS.includes(m[0])) {
      return `Unbekannter Platzhalter ${m[0]}. Erlaubt: ${PLACEHOLDERS.join(", ")}`;
    }
  }
  return null;
}

/** Example paths for the settings page. */
export function previewName(cfg: NamingConfig): { series: string; movie: string } {
  const ep = renderTemplate(cfg.seriesTemplate, {
    show: "Doctor Who",
    year: 2005,
    season: 1,
    episodes: [1],
    title: "Rose",
  });
  const movie = renderTemplate(cfg.movieTemplate, {
    show: "Beispielfilm",
    year: 2010,
    season: 0,
    episodes: [],
    title: "Beispielfilm",
  });
  const year = (y: number) => (cfg.folderYear === false ? "" : ` (${y})`);
  return {
    series: `${cfg.seriesDir}\\Doctor Who${year(2005)}\\Season 01\\${ep}.mkv`,
    movie: `${cfg.moviesDir}\\Beispielfilm${year(2010)}\\${movie}.mkv`,
  };
}
