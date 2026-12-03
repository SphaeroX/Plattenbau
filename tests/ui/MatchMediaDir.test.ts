import { fireEvent, render, screen, waitFor } from "@testing-library/svelte";
import { beforeEach, describe, expect, it, vi } from "vitest";

import Match from "../../src/lib/pages/Match.svelte";
import { session } from "../../src/lib/session.svelte";
import type { SearchHit, SourceAnalysis, Title } from "../../src/lib/types";

vi.mock("../../src/lib/api", () => ({
  guessDisc: vi.fn(),
  guessMediaKind: vi.fn(),
  searchMedia: vi.fn(),
  seriesDetails: vi.fn(),
  movieDetails: vi.fn(),
  seasonDetails: vi.fn(),
  findMediaFolder: vi.fn(),
  proposePlan: vi.fn().mockResolvedValue({ plan: { items: [] }, startEpisode: 1 }),
  previewTargets: vi.fn().mockResolvedValue([]),
}));

import {
  findMediaFolder,
  guessDisc,
  guessMediaKind,
  proposePlan,
  searchMedia,
  seasonDetails,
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

const existing = "F:\\Archiv\\Serien\\Two and a Half Men (2003)";

beforeEach(() => {
  vi.clearAllMocks();
  session.analysis = {
    kind: "dvd",
    name: "TWO_AND_A_HALF_MEN_YR2",
    path: "E:\\",
    titles: [title(1, 1300), title(2, 1310)],
    warnings: [],
    unreadable: [],
  } as unknown as SourceAnalysis;
  session.selection = null;
  session.plan = null;
  session.season = null;
  session.targetDir = "F:\\Archiv";
  session.mediaDir = "";
  vi.mocked(guessDisc).mockResolvedValue({
    query: "Two and a Half Men",
    season: null,
    disc: null,
    year: null,
  });
  vi.mocked(guessMediaKind).mockResolvedValue({ kind: "series", confidence: 0.5, reason: "" });
  vi.mocked(searchMedia).mockResolvedValue({
    hits: [
      { id: "130", kind: "series", provider: "tvmaze", title: "Two and a Half Men", year: 2004 },
    ] as unknown as SearchHit[],
    warnings: [],
  });
  vi.mocked(seriesDetails).mockResolvedValue({
    series: {
      title: "Two and a Half Men",
      year: 2004,
      seasons: [],
      ids: { tvmaze: "130" },
    },
    warnings: [],
  } as never);
  vi.mocked(seasonDetails).mockResolvedValue({
    season: { number: 1, episodes: [] },
    warnings: [],
  } as never);
});

async function pickShow() {
  render(Match);
  await fireEvent.click(await screen.findByRole("radio", { name: "Two and a Half Men (2004)" }));
}

describe("Zielordner der Serie", () => {
  it("übernimmt einen vorhandenen Serienordner", async () => {
    vi.mocked(findMediaFolder).mockResolvedValue(existing);
    await pickShow();
    await waitFor(() =>
      expect(findMediaFolder).toHaveBeenCalledWith(
        "F:\\Archiv",
        { kind: "series", title: "Two and a Half Men", year: 2004 },
        { tvmaze: "130" },
      ),
    );
    const field = (await screen.findByLabelText("Zielordner")) as HTMLInputElement;
    await waitFor(() => expect(field.value).toBe(existing));
    expect(screen.getByText(/vorhandener Ordner/i)).toBeTruthy();
    await waitFor(() =>
      expect(vi.mocked(proposePlan).mock.calls.at(-1)?.[0].mediaDir).toBe(existing),
    );
  });

  it("lässt den Ordner von Hand ändern", async () => {
    vi.mocked(findMediaFolder).mockResolvedValue(null);
    await pickShow();
    const field = (await screen.findByLabelText("Zielordner")) as HTMLInputElement;
    expect(field.value).toBe("");
    expect(field.placeholder).toContain("Two and a Half Men (2004)");
    await fireEvent.input(field, { target: { value: "Two and a Half Men" } });
    expect(session.mediaDir).toBe("Two and a Half Men");
  });
});
