import type { Title } from "./types";

/** Which titles the "Gefundene Titel" table shows (Task_38). */
export interface TitleFilter {
  /** Minutes, inclusive; `null` = no bound. */
  minMins: number | null;
  maxMins: number | null;
  /** Same length (± 2 s) and same tracks as an earlier title, or flagged duplicate. */
  hideDuplicates: boolean;
  /** Under 2 minutes (menu loops) or flagged short. */
  hideShort: boolean;
  /** Flagged "play all", or as long as at least three other titles together. */
  hidePlayAll: boolean;
}

export const NO_FILTER: TitleFilter = {
  minMins: null,
  maxMins: null,
  hideDuplicates: false,
  hideShort: false,
  hidePlayAll: false,
};

const SHORT_SECS = 120;
const SAME_LENGTH_SECS = 2;

export function filterActive(f: TitleFilter): boolean {
  return (
    f.minMins !== null || f.maxMins !== null || f.hideDuplicates || f.hideShort || f.hidePlayAll
  );
}

const isShort = (t: Title) =>
  t.durationSecs < SHORT_SECS || t.flags.some((f) => f.kind === "short");

const tracks = (t: Title) =>
  [...t.audio.map((a) => `a:${a.lang}`), ...t.subtitles.map((s) => `s:${s.lang}`)].join(",");

/** Mirrors `is_sum_of_parts` in `core/src/matching.rs` (at least three parts). */
function isPlayAll(t: Title, titles: Title[]): boolean {
  if (t.flags.some((f) => f.kind === "playAll")) return true;
  // The core knew the disc structure: its flags are the answer.
  if (t.structureKnown) return false;
  const d = t.durationSecs;
  const parts = titles
    .filter((o) => o !== t && o.flags.length === 0 && !isShort(o) && o.durationSecs < d * 0.9)
    .map((o) => o.durationSecs);
  if (parts.length < 3) return false;
  const sum = parts.reduce((a, b) => a + b, 0);
  return Math.abs(sum - d) <= Math.max(d * 0.03, 60);
}

/** Numbers of the titles the table shows. */
export function applyFilter(titles: Title[], f: TitleFilter): Set<number> {
  const shown = new Set<number>();
  const kept: Title[] = [];
  for (const t of titles) {
    const mins = t.durationSecs / 60;
    if (f.minMins !== null && mins < f.minMins) continue;
    if (f.maxMins !== null && mins > f.maxMins) continue;
    if (f.hideShort && isShort(t)) continue;
    if (f.hidePlayAll && isPlayAll(t, titles)) continue;
    if (f.hideDuplicates) {
      if (t.flags.some((x) => x.kind === "duplicate")) continue;
      const twin = kept.some(
        (k) =>
          Math.abs(k.durationSecs - t.durationSecs) <= SAME_LENGTH_SECS && tracks(k) === tracks(t),
      );
      if (twin) continue;
    }
    kept.push(t);
    shown.add(t.number);
  }
  return shown;
}

/** Selected titles the filter hides (they would still be exported). */
export function hiddenSelected(titles: Title[], visible: Set<number>): number {
  return titles.filter((t) => t.selected && !visible.has(t.number)).length;
}
