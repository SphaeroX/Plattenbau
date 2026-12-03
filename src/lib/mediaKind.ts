import type { KindGuess, MediaKind, SearchHit } from "./types";

/** Mirrors `matching::CONFIDENT_KIND`: preselect and question contradictions. */
export const CONFIDENT_KIND = 0.75;

/** Hits of the preferred kind first; the order inside each kind stays. */
export function sortHits(hits: SearchHit[], prefer: MediaKind | null): SearchHit[] {
  if (!prefer) return hits;
  return [...hits.filter((h) => h.kind === prefer), ...hits.filter((h) => h.kind !== prefer)];
}

/** The disc clearly looks like the other kind than the one chosen. */
export function kindMismatch(guess: KindGuess | null, chosen: MediaKind): boolean {
  return !!guess?.kind && guess.confidence >= CONFIDENT_KIND && guess.kind !== chosen;
}

export const kindLabel = (k: MediaKind) => (k === "series" ? "Serie" : "Film");
