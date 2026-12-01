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
  const base = { part: null, range: null, durationSecs: 2700, confidence: 0.9, deviationSecs: 0 };
  return {
    items: [
      { ...base, titleNumber: 3, assignment: { kind: "episodes", season: 1, numbers: [3] } },
      {
        ...base,
        titleNumber: 4,
        durationSecs: 0,
        assignment: {
          kind: "unreadable",
          reason: "Lesefehler – die Disc ist evtl. verkratzt oder verschmutzt.",
        },
      },
      { ...base, titleNumber: 5, assignment: { kind: "episodes", season: 1, numbers: [5] } },
      {
        ...base,
        titleNumber: 6,
        assignment: { kind: "extra", extra: "other", name: "Extra 1" },
      },
    ],
  };
}

const episodes = [ep(3, "Drei"), ep(4, "Vier"), ep(5, "Fünf")];

describe("MatchTable – nicht lesbare Titel und manuelle Benennung", () => {
  it("zeigt nicht lesbare Titel ausgegraut mit Begründung und ohne Auswahl", () => {
    const props = $state({ plan: plan(), episodes, season: 1, movie: false });
    render(MatchTable, props);
    expect(screen.getByText("Nicht lesbar")).toBeTruthy();
    expect(
      screen.getByText("Lesefehler – die Disc ist evtl. verkratzt oder verschmutzt."),
    ).toBeTruthy();
    expect(screen.queryByLabelText("Zuordnung für Titel 04")).toBeNull();
    const row = screen.getByText("Nicht lesbar").closest("tr")!;
    expect(row.classList.contains("unreadable")).toBe(true);
    expect(row.getAttribute("aria-disabled")).toBe("true");
  });

  it("Episodentitel von Hand eintippen", async () => {
    const props = $state({ plan: plan(), episodes, season: 1, movie: false });
    render(MatchTable, props);
    const input = screen.getByLabelText("Episodentitel für Titel 03") as HTMLInputElement;
    expect(input.placeholder).toBe("Drei");
    await fireEvent.input(input, { target: { value: "Mein Titel" } });
    expect(props.plan.items[0]!.assignment).toEqual({
      kind: "namedEpisodes",
      season: 1,
      numbers: [3],
      title: "Mein Titel",
    });
    expect(props.plan.items[0]!.confidence).toBe(1);
  });

  it("Episodennummer von Hand setzen", async () => {
    const props = $state({ plan: plan(), episodes, season: 1, movie: false });
    render(MatchTable, props);
    const input = screen.getByLabelText("Episodennummer für Titel 05") as HTMLInputElement;
    expect(input.value).toBe("5");
    await fireEvent.input(input, { target: { value: "9" } });
    expect(props.plan.items[2]!.assignment).toEqual({ kind: "episodes", season: 1, numbers: [9] });
  });

  it("Extras bekommen einen eigenen Namen", async () => {
    const props = $state({ plan: plan(), episodes, season: 1, movie: false });
    render(MatchTable, props);
    const input = screen.getByLabelText("Name für Titel 06") as HTMLInputElement;
    expect(input.value).toBe("Extra 1");
    await fireEvent.input(input, { target: { value: "Making-of" } });
    expect(props.plan.items[3]!.assignment).toEqual({
      kind: "extra",
      extra: "other",
      name: "Making-of",
    });
  });

  it("ohne Episodenliste: Episode von Hand wählt die nächste Nummer", async () => {
    const props = $state({ plan: plan(), episodes: [] as Episode[], season: 1, movie: false });
    render(MatchTable, props);
    const first = screen.getByLabelText("Zuordnung für Titel 03") as HTMLSelectElement;
    expect(first.value).toBe("ep:1:3");
    const extra = screen.getByLabelText("Zuordnung für Titel 06") as HTMLSelectElement;
    await fireEvent.change(extra, { target: { value: "ep:manual" } });
    expect(props.plan.items[3]!.assignment).toEqual({ kind: "episodes", season: 1, numbers: [6] });
  });
});
