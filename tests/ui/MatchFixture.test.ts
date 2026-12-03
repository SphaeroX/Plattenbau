import { fireEvent, render, screen, waitFor } from "@testing-library/svelte";
import { beforeEach, describe, expect, it, vi } from "vitest";

import Match from "../../src/lib/pages/Match.svelte";
import { session } from "../../src/lib/session.svelte";
import type { SourceAnalysis, Title } from "../../src/lib/types";

const save = vi.fn();
vi.mock("@tauri-apps/plugin-dialog", () => ({ save: (...a: unknown[]) => save(...a) }));

vi.mock("../../src/lib/api", () => ({
  guessDisc: vi.fn().mockResolvedValue({ query: "Show", season: 1, disc: 2, year: null }),
  guessMediaKind: vi.fn().mockResolvedValue({ kind: "series", confidence: 0.9, reason: "Staffel" }),
  searchMedia: vi.fn().mockResolvedValue({ hits: [], warnings: [] }),
  seriesDetails: vi.fn(),
  movieDetails: vi.fn(),
  seasonDetails: vi.fn(),
  proposePlan: vi.fn().mockResolvedValue({ plan: { items: [] }, startEpisode: 1 }),
  previewTargets: vi.fn().mockResolvedValue([]),
  exportDiscFixture: vi.fn().mockResolvedValue("C:/Fehler/SHOW_S1_D2.json"),
}));

import { exportDiscFixture } from "../../src/lib/api";

const title = { number: 1, durationSecs: 1300, flags: [], selected: true } as unknown as Title;
const analysis = {
  kind: "dvd",
  name: "SHOW_S1_D2",
  path: "E:/",
  titles: [title],
  warnings: [],
  unreadable: [],
} as unknown as SourceAnalysis;

beforeEach(() => {
  vi.clearAllMocks();
  session.analysis = structuredClone(analysis);
  session.selection = null;
  session.season = null;
  session.plan = null;
});

describe("Disc-Struktur für Fehlerbericht speichern", () => {
  it("fragt nach dem Speicherort und exportiert Analyse, Plan und Disc-Nummer", async () => {
    save.mockResolvedValue("C:/Fehler/SHOW_S1_D2.json");
    render(Match);
    await waitFor(() =>
      expect((screen.getByLabelText("Disc") as HTMLInputElement).value).toBe("2"),
    );
    await fireEvent.click(screen.getByRole("button", { name: /Disc-Struktur speichern/ }));
    await waitFor(() => expect(exportDiscFixture).toHaveBeenCalledOnce());
    expect(save.mock.calls[0]![0].defaultPath).toBe("SHOW_S1_D2.json");
    const [a, eps, plan, disc, path] = vi.mocked(exportDiscFixture).mock.calls[0]!;
    expect(a.name).toBe("SHOW_S1_D2");
    expect(eps).toEqual([]);
    expect(plan).toBeNull();
    expect(disc).toBe(2);
    expect(path).toBe("C:/Fehler/SHOW_S1_D2.json");
    expect((await screen.findByRole("status", { name: "Export" })).textContent).toContain(
      "C:/Fehler/SHOW_S1_D2.json",
    );
  });

  it("Abbrechen im Dialog exportiert nichts", async () => {
    save.mockResolvedValue(null);
    render(Match);
    await fireEvent.click(await screen.findByRole("button", { name: /Disc-Struktur speichern/ }));
    await waitFor(() => expect(save).toHaveBeenCalled());
    expect(exportDiscFixture).not.toHaveBeenCalled();
  });
});
