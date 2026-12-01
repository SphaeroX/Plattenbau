import { fireEvent, render, screen } from "@testing-library/svelte";
import { beforeEach, describe, expect, it, vi } from "vitest";

import TitleTable from "../../src/lib/components/TitleTable.svelte";
import type { Title } from "../../src/lib/types";

vi.mock("../../src/lib/api", () => ({
  bluraySetPlaylist: vi.fn().mockResolvedValue(undefined),
}));

import { bluraySetPlaylist } from "../../src/lib/api";

function title(n: number, patch: Partial<Title> = {}): Title {
  return {
    number: n,
    input: { kind: "blurayTitle", path: "E:\\", playlist: n },
    durationSecs: 450,
    chapters: [],
    video: null,
    audio: [],
    subtitles: [],
    flags: [],
    selected: n === 800,
    bluray: {
      playlist: n,
      angles: 1,
      playitems: 10,
      clips: ["00001"],
      obfuscated: true,
      segments: [],
    },
    ...patch,
  };
}

describe("TitleTable – Blu-ray", () => {
  beforeEach(() => vi.mocked(bluraySetPlaylist).mockClear());

  it("zeigt Playlist, Segmentanzahl und Verdikt", () => {
    render(TitleTable, {
      titles: [
        title(800, { obfuscation: "confirmed" }),
        title(801, { obfuscation: "alternative" }),
        title(802, { obfuscation: "suspected" }),
      ],
      discId: "0123456789abcdef0123456789abcdef01234567",
    });
    expect(screen.getByText("00800")).toBeTruthy();
    expect(screen.getByText("bestätigt")).toBeTruthy();
    expect(screen.getByText("Alternative")).toBeTruthy();
    expect(screen.getByText("verdächtig")).toBeTruthy();
    expect(screen.getAllByText("10").length).toBe(3);
  });

  it("merkt die Playlist der Zeile mit Disc-ID", async () => {
    render(TitleTable, {
      titles: [title(800, { obfuscation: "suspected" })],
      discId: "0123456789abcdef0123456789abcdef01234567",
    });
    await fireEvent.click(screen.getByLabelText("Playlist 800 als richtig merken"));
    expect(bluraySetPlaylist).toHaveBeenCalledWith("0123456789abcdef0123456789abcdef01234567", 800);
  });

  it("zeigt ohne Disc-ID keinen Merken-Knopf", () => {
    render(TitleTable, { titles: [title(800, { obfuscation: "suspected" })], discId: null });
    expect(screen.queryByLabelText("Playlist 800 als richtig merken")).toBeNull();
  });

  it("markiert BD+-Risiko mit Tooltip", () => {
    render(TitleTable, { titles: [title(800, { bdplusRisk: true })] });
    expect(screen.getByTitle(/BD\+/).textContent).toContain("BD+");
  });

  it("kennzeichnet transparent gelesene Titel", () => {
    render(TitleTable, { titles: [title(800, { transparent: true })] });
    expect(screen.getByText("Transparent")).toBeTruthy();
  });
});
