import { describe, expect, it } from "vitest";

import {
  assignmentLabel,
  assignmentOptions,
  assignmentToValue,
  isConfident,
  valueToAssignment,
} from "../../src/lib/plan";
import type { Assignment, Episode } from "../../src/lib/types";

const ep = (n: number, title: string): Episode => ({
  season: 1,
  number: n,
  title,
  overview: "",
  airDate: null,
  runtimeMins: 45,
  still: null,
  source: "tmdb",
});
const episodes = [ep(1, "Rose"), ep(2, "The End of the World"), ep(3, "The Unquiet Dead")];

describe("plan helpers", () => {
  it("wandelt Zuordnungen in Dropdown-Werte und zurück", () => {
    const cases: Assignment[] = [
      { kind: "episodes", season: 1, numbers: [2] },
      { kind: "episodes", season: 1, numbers: [2, 3] },
      { kind: "extra", extra: "behindTheScenes", name: "Extra 1" },
      { kind: "movie" },
      { kind: "ignore" },
    ];
    for (const a of cases) {
      expect(valueToAssignment(assignmentToValue(a), 1, "Extra 1")).toEqual(a);
    }
  });

  it("beschriftet Episoden mit SxxEyy und Titel", () => {
    expect(assignmentLabel({ kind: "episodes", season: 1, numbers: [1] }, episodes)).toBe(
      "S01E01 · Rose",
    );
    expect(assignmentLabel({ kind: "episodes", season: 1, numbers: [2, 3] }, episodes)).toBe(
      "S01E02–E03 · The End of the World / The Unquiet Dead",
    );
    expect(assignmentLabel({ kind: "extra", extra: "trailer", name: "x" }, episodes)).toBe(
      "Extra · Trailer",
    );
  });

  it("bietet Episoden, Doppelfolgen, Extras und Ignorieren an", () => {
    const opts = assignmentOptions(episodes, 1, false);
    const labels = opts.map((o) => o.label);
    expect(labels).toContain("S01E03 · The Unquiet Dead");
    expect(labels).toContain("S01E01–E02 · Rose / The End of the World");
    expect(labels).toContain("Extra · Hinter den Kulissen");
    expect(labels).toContain("Ignorieren");
    expect(labels).not.toContain("Film");
    expect(assignmentOptions([], 1, true).map((o) => o.label)).toContain("Film");
  });

  it("Konfidenzschwelle", () => {
    expect(isConfident(0.7)).toBe(true);
    expect(isConfident(0.69)).toBe(false);
  });
});
