import { render, screen } from "@testing-library/svelte";
import { describe, expect, it } from "vitest";

import TitleTable from "../../src/lib/components/TitleTable.svelte";
import type { Title } from "../../src/lib/types";

const reason =
  "Lesefehler, Disc evtl. verkratzt. Der Titel wird Sektor für Sektor gerettet, nur unlesbare Stellen fehlen.";

function title(n: number, rescue: string | null = null): Title {
  return {
    number: n,
    input: { kind: "dvdTitle", path: "D:\\", title: n },
    durationSecs: 1300,
    chapters: [],
    video: null,
    audio: [],
    subtitles: [],
    flags: [],
    selected: true,
    rescue,
  } as Title;
}

describe("TitleTable – Titel zur Rettung", () => {
  it("zeigt „Wird gerettet“ mit Begründung und bleibt auswählbar", () => {
    const props = $state({ titles: [title(1), title(2, reason)] });
    render(TitleTable, props);
    const chip = screen.getByText("Wird gerettet");
    expect(chip.getAttribute("title")).toBe(reason);
    const box = screen.getByLabelText("Titel 2 auswählen") as HTMLInputElement;
    expect(box.disabled).toBe(false);
    expect(box.checked).toBe(true);
    expect(screen.getAllByText("Wird gerettet")).toHaveLength(1);
  });
});

describe("TitleTable – Blickwinkel", () => {
  it("zeigt mehrere Blickwinkel einer Playlist an", () => {
    const multi = {
      ...title(800),
      bluray: { playlist: 800, angles: 3, playitems: 1, clips: ["00001"], obfuscated: false },
    } as Title;
    const single = {
      ...title(801),
      bluray: { playlist: 801, angles: 1, playitems: 1, clips: ["00002"], obfuscated: false },
    } as Title;
    const props = $state({ titles: [multi, single] });
    render(TitleTable, props);
    const chips = screen.getAllByText(/Blickwinkel/);
    expect(chips).toHaveLength(1);
    expect(chips[0]!.textContent).toBe("3 Blickwinkel");
  });
});
