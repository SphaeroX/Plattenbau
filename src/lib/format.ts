import type { TitleFlag } from "./types";

/** Seconds → `h:mm:ss`. */
export function formatDuration(secs: number): string {
  if (!Number.isFinite(secs) || secs < 0) return "–";
  const s = Math.round(secs);
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const r = s % 60;
  return `${h}:${String(m).padStart(2, "0")}:${String(r).padStart(2, "0")}`;
}

const LANGS: Record<string, string> = {
  ger: "Deutsch",
  eng: "English",
  fre: "Français",
  spa: "Español",
  ita: "Italiano",
  dut: "Nederlands",
  jpn: "日本語",
  pol: "Polski",
  rus: "Русский",
  por: "Português",
  swe: "Svenska",
  dan: "Dansk",
  fin: "Suomi",
  nor: "Norsk",
  tur: "Türkçe",
  cze: "Čeština",
  hun: "Magyar",
  gre: "Ελληνικά",
  chi: "中文",
  kor: "한국어",
  und: "Unbekannt",
};

/** ISO 639-2/B code → language name (code itself if unknown). */
export function langName(code: string): string {
  return LANGS[code] ?? code;
}

/** Unique language names in first-seen order, `–` if none. */
export function langList(codes: string[]): string {
  const unique = [...new Set(codes)];
  return unique.length === 0 ? "–" : unique.map(langName).join(", ");
}

export function flagLabel(flag: TitleFlag): string {
  switch (flag.kind) {
    case "short":
      return "Kurz";
    case "playAll":
      return "Play-All";
    case "duplicate":
      return `Doppelt (wie Titel ${flag.of})`;
    case "variant":
      return `Andere Fassung von Titel ${flag.of}`;
    case "part":
      return `Teil von Titel ${flag.of}`;
  }
}

/** Remaining time in words, e.g. `Restzeit ca. 1 h 12 min`. */
export function formatEta(secs: number | null): string {
  if (secs === null || !Number.isFinite(secs)) return "Restzeit wird berechnet …";
  if (secs < 60) return "Restzeit unter 1 min";
  const min = Math.round(secs / 60);
  const h = Math.floor(min / 60);
  const m = min % 60;
  return h > 0 ? `Restzeit ca. ${h} h ${m} min` : `Restzeit ca. ${m} min`;
}
