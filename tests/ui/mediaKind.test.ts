import { describe, expect, it } from "vitest";

import { CONFIDENT_KIND, kindMismatch, sortHits } from "../../src/lib/mediaKind";
import type { KindGuess, SearchHit } from "../../src/lib/types";

const hit = (id: string, kind: "series" | "movie"): SearchHit =>
  ({ id, kind, provider: "tmdb", title: id, year: null }) as unknown as SearchHit;

const guess = (kind: KindGuess["kind"], confidence: number): KindGuess => ({
  kind,
  confidence,
  reason: "Grund",
});

describe("Serie oder Film", () => {
  it("sortiert Treffer der erkannten Art nach vorn und behält sonst die Reihenfolge", () => {
    const hits = [hit("a", "series"), hit("b", "movie"), hit("c", "series"), hit("d", "movie")];
    expect(sortHits(hits, "movie").map((h) => h.id)).toEqual(["b", "d", "a", "c"]);
    expect(sortHits(hits, null).map((h) => h.id)).toEqual(["a", "b", "c", "d"]);
  });

  it("meldet einen Widerspruch nur bei sicherer Erkennung", () => {
    expect(kindMismatch(guess("movie", CONFIDENT_KIND), "series")).toBe(true);
    expect(kindMismatch(guess("movie", 0.9), "movie")).toBe(false);
    expect(kindMismatch(guess("movie", 0.5), "series")).toBe(false);
    expect(kindMismatch(guess(null, 0.9), "series")).toBe(false);
    expect(kindMismatch(null, "series")).toBe(false);
  });
});
