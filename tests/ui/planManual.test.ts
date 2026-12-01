import { describe, expect, it } from "vitest";

import {
  assignmentLabel,
  assignmentOptions,
  assignmentToValue,
  MANUAL_EPISODE,
  nextEpisodeNumber,
  withCustomTitle,
  withEpisodeNumber,
} from "../../src/lib/plan";
import type { Assignment, PlanItem } from "../../src/lib/types";

const item = (assignment: Assignment, titleNumber = 1): PlanItem => ({
  titleNumber,
  part: null,
  range: null,
  durationSecs: 2700,
  assignment,
  confidence: 1,
  deviationSecs: null,
});

describe("manuelle Benennung", () => {
  it("eigener Titel behält die Episode im Dropdown", () => {
    const a: Assignment = { kind: "namedEpisodes", season: 1, numbers: [2], title: "Mein Titel" };
    expect(assignmentToValue(a)).toBe("ep:1:2");
    expect(assignmentLabel(a, [])).toBe("S01E02 · Mein Titel");
  });

  it("Titel eintippen und wieder löschen", () => {
    const a: Assignment = { kind: "episodes", season: 1, numbers: [3] };
    const named = withCustomTitle(a, "Eigener Name");
    expect(named).toEqual({
      kind: "namedEpisodes",
      season: 1,
      numbers: [3],
      title: "Eigener Name",
    });
    expect(withCustomTitle(named, "  ")).toEqual(a);
    const extra: Assignment = { kind: "extra", extra: "trailer", name: "Extra 1" };
    expect(withCustomTitle(extra, "Kinotrailer")).toEqual({ ...extra, name: "Kinotrailer" });
  });

  it("Episodennummer von Hand setzen, Doppelfolge bleibt Doppelfolge", () => {
    expect(withEpisodeNumber({ kind: "episodes", season: 1, numbers: [2, 3] }, 7)).toEqual({
      kind: "episodes",
      season: 1,
      numbers: [7, 8],
    });
    expect(
      withEpisodeNumber({ kind: "namedEpisodes", season: 2, numbers: [1], title: "X" }, 4),
    ).toEqual({ kind: "namedEpisodes", season: 2, numbers: [4], title: "X" });
  });

  it("nächste freie Nummer folgt auf die vorherige Episode", () => {
    const items = [
      item({ kind: "episodes", season: 1, numbers: [3, 4] }),
      item({ kind: "unreadable", reason: "kaputt" }, 2),
      item({ kind: "extra", extra: "other", name: "Extra 1" }, 3),
    ];
    expect(nextEpisodeNumber(items, 2)).toBe(5);
    expect(nextEpisodeNumber(items, 0)).toBe(1);
  });

  it("Dropdown bietet Episode von Hand an, auch ohne Episodenliste", () => {
    const opts = assignmentOptions([], 1, false);
    expect(opts.find((o) => o.value === MANUAL_EPISODE)?.label).toBe("Episode (Nummer von Hand)");
  });

  it("nicht lesbare Titel haben eine eigene Beschriftung", () => {
    expect(assignmentLabel({ kind: "unreadable", reason: "x" }, [])).toBe("Nicht lesbar");
  });
});
