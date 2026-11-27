import { fireEvent, render, screen } from "@testing-library/svelte";
import { describe, expect, it } from "vitest";

import MatchTable from "../../src/lib/components/MatchTable.svelte";
import type { Episode, MatchPlan } from "../../src/lib/types";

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

function plan(): MatchPlan {
  return {
    items: [
      {
        titleNumber: 1,
        part: null,
        range: null,
        durationSecs: 2688,
        assignment: { kind: "episodes", season: 1, numbers: [1] },
        confidence: 0.95,
        deviationSecs: 12,
      },
      {
        titleNumber: 6,
        part: null,
        range: null,
        durationSecs: 680,
        assignment: { kind: "extra", extra: "other", name: "Extra 1" },
        confidence: 0.4,
        deviationSecs: null,
      },
    ],
  };
}

describe("MatchTable", () => {
  it("zeigt Zuordnung, Laufzeit, Abweichung und Konfidenz", () => {
    const props = $state({
      plan: plan(),
      episodes: [ep(1, "Rose"), ep(2, "Ende")],
      season: 1,
      movie: false,
    });
    render(MatchTable, props);
    expect(screen.getByText("0:44:48")).toBeTruthy();
    expect(screen.getByText("+0:12")).toBeTruthy();
    expect(screen.getByLabelText("sicher")).toBeTruthy();
    expect(screen.getByLabelText("bitte prüfen")).toBeTruthy();
    const select = screen.getByLabelText("Zuordnung für Titel 01") as HTMLSelectElement;
    expect(select.value).toBe("ep:1:1");
  });

  it("Dropdown-Änderung aktualisiert den Plan", async () => {
    const props = $state({
      plan: plan(),
      episodes: [ep(1, "Rose"), ep(2, "Ende")],
      season: 1,
      movie: false,
    });
    render(MatchTable, props);
    const select = screen.getByLabelText("Zuordnung für Titel 06") as HTMLSelectElement;
    await fireEvent.change(select, { target: { value: "ep:1:2" } });
    expect(props.plan.items[1]!.assignment).toEqual({ kind: "episodes", season: 1, numbers: [2] });
    expect(props.plan.items[1]!.confidence).toBe(1);
  });

  it("zeigt Teile geteilter Titel", () => {
    const p = plan();
    p.items[0]!.part = 2;
    const props = $state({ plan: p, episodes: [ep(1, "Rose")], season: 1, movie: false });
    render(MatchTable, props);
    expect(screen.getByText("01 · Teil 2")).toBeTruthy();
  });

  it("zeigt die Zielpfade und markiert vorhandene Dateien", () => {
    const props = $state({
      plan: plan(),
      episodes: [ep(1, "Rose")],
      season: 1,
      movie: false,
      targets: [
        {
          path: "F:\\Archiv\\Serien\\Doctor Who (2005)\\Season 01\\Doctor Who (2005) - S01E01 - Rose.mkv",
          exists: true,
        },
        { path: null, exists: false },
      ],
    });
    render(MatchTable, props);
    expect(screen.getByText("Doctor Who (2005) - S01E01 - Rose.mkv")).toBeTruthy();
    expect(screen.getByText("existiert bereits")).toBeTruthy();
    expect(screen.getByText("wird nicht exportiert")).toBeTruthy();
  });
});
