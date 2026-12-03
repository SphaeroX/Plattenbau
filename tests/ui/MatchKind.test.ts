import { fireEvent, render, screen, waitFor } from "@testing-library/svelte";
import { beforeEach, describe, expect, it, vi } from "vitest";

import Match from "../../src/lib/pages/Match.svelte";
import { session } from "../../src/lib/session.svelte";
import type { KindGuess, SearchHit, SourceAnalysis, Title } from "../../src/lib/types";

vi.mock("../../src/lib/api", () => ({
  guessDisc: vi.fn(),
  guessMediaKind: vi.fn(),
  searchMedia: vi.fn(),
  seriesDetails: vi.fn(),
  movieDetails: vi.fn(),
  seasonDetails: vi.fn(),
  proposePlan: vi.fn().mockResolvedValue({ plan: { items: [] }, startEpisode: 1 }),
  previewTargets: vi.fn().mockResolvedValue([]),
}));

import {
  guessDisc,
  guessMediaKind,
  movieDetails,
  searchMedia,
  seriesDetails,
} from "../../src/lib/api";

const title = (n: number, secs: number): Title =>
  ({
    number: n,
    input: { kind: "dvdTitle", path: "E:\\", title: n },
    durationSecs: secs,
    chapters: [],
    video: null,
    audio: [],
    subtitles: [],
    flags: [],
    selected: true,
  }) as Title;

const analysis: SourceAnalysis = {
  kind: "dvd",
  name: "INCEPTION",
  path: "E:\\",
  titles: [title(1, 6720), title(2, 240)],
  warnings: [],
  unreadable: [],
} as unknown as SourceAnalysis;

const hits: SearchHit[] = [
  { id: "s1", kind: "series", provider: "tmdb", title: "Inception: Die Serie", year: 2020 },
  { id: "m1", kind: "movie", provider: "tmdb", title: "Inception", year: 2010 },
] as unknown as SearchHit[];

function setGuess(g: KindGuess) {
  vi.mocked(guessMediaKind).mockResolvedValue(g);
}

beforeEach(() => {
  vi.clearAllMocks();
  session.analysis = structuredClone(analysis);
  session.selection = null;
  session.plan = null;
  session.season = null;
  vi.mocked(guessDisc).mockResolvedValue({
    query: "Inception",
    season: null,
    disc: null,
    year: null,
  });
  vi.mocked(searchMedia).mockResolvedValue({ hits, warnings: [] });
  vi.mocked(movieDetails).mockResolvedValue({
    movie: { id: "m1", title: "Inception", year: 2010 },
    warnings: [],
  } as never);
  vi.mocked(seriesDetails).mockResolvedValue({
    series: { id: "s1", title: "Inception: Die Serie", year: 2020, seasons: [] },
    warnings: [],
  } as never);
});

describe("Serie oder Film erkennen", () => {
  it("übernimmt eine sichere Erkennung als Typ und sucht gezielt", async () => {
    setGuess({ kind: "movie", confidence: 0.85, reason: "1 Titel mit 1:52 h – Film." });
    render(Match);
    await waitFor(() => expect(searchMedia).toHaveBeenCalledWith("Inception", "movie"));
    expect((screen.getByLabelText("Typ") as HTMLSelectElement).value).toBe("movie");
    expect(screen.getByText(/1 Titel mit 1:52 h/)).toBeTruthy();
  });

  it("bleibt bei unsicherer Erkennung automatisch, sortiert aber die Treffer", async () => {
    setGuess({ kind: "movie", confidence: 0.6, reason: "eher Film" });
    render(Match);
    await waitFor(() => expect(searchMedia).toHaveBeenCalledWith("Inception", null));
    expect((screen.getByLabelText("Typ") as HTMLSelectElement).value).toBe("auto");
    const radios = await screen.findAllByRole("radio");
    expect(radios[0]!.getAttribute("aria-label")).toBe("Inception (2010)");
  });

  it("fragt nach, wenn ein Serien-Treffer einer Film-Disc gewählt wird", async () => {
    setGuess({ kind: "movie", confidence: 0.9, reason: "1 Titel mit 1:52 h – Film." });
    render(Match);
    // Confident: the search is filtered to movies, so switch to "auto" by hand.
    await waitFor(() => expect(searchMedia).toHaveBeenCalled());
    const typ = screen.getByLabelText("Typ") as HTMLSelectElement;
    await fireEvent.change(typ, { target: { value: "auto" } });
    await fireEvent.click(screen.getByRole("button", { name: "Suchen" }));
    await fireEvent.click(
      await screen.findByRole("radio", { name: "Inception: Die Serie (2020)" }),
    );

    const alert = await screen.findByRole("alert");
    expect(alert.textContent).toContain("Film");
    expect(seriesDetails).not.toHaveBeenCalled();

    await fireEvent.click(screen.getByRole("button", { name: "Trotzdem als Serie übernehmen" }));
    await waitFor(() => expect(seriesDetails).toHaveBeenCalled());
  });

  it("„Als Film behandeln“ sucht nur Filme", async () => {
    setGuess({ kind: "movie", confidence: 0.9, reason: "Film." });
    render(Match);
    await waitFor(() => expect(searchMedia).toHaveBeenCalled());
    await fireEvent.change(screen.getByLabelText("Typ"), { target: { value: "auto" } });
    await fireEvent.click(screen.getByRole("button", { name: "Suchen" }));
    await fireEvent.click(
      await screen.findByRole("radio", { name: "Inception: Die Serie (2020)" }),
    );
    await fireEvent.click(await screen.findByRole("button", { name: "Als Film behandeln" }));
    await waitFor(() => expect(searchMedia).toHaveBeenLastCalledWith("Inception", "movie"));
    expect(screen.queryByRole("alert")).toBeNull();
    expect(seriesDetails).not.toHaveBeenCalled();
  });
});
