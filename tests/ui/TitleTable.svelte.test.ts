import { fireEvent, render, screen } from "@testing-library/svelte";
import { describe, expect, it } from "vitest";

import TitleTable from "../../src/lib/components/TitleTable.svelte";
import type { Title } from "../../src/lib/types";

function title(n: number, secs: number, flags: Title["flags"] = []): Title {
  return {
    number: n,
    input: { kind: "dvdTitle", path: "E:\\", title: n },
    durationSecs: secs,
    chapters: [{ startSecs: 0, endSecs: secs, title: null }],
    video: null,
    audio: [{ streamIndex: 1, codec: "ac3", lang: "ger", channels: 2, title: null }],
    subtitles: [{ streamIndex: 2, codec: "dvd_subtitle", lang: "eng", forced: false, title: null }],
    flags,
    selected: flags.length === 0,
  };
}

describe("TitleTable", () => {
  it("zeigt Titel mit Laufzeit, Sprachen und Markierungen", () => {
    render(TitleTable, { titles: [title(1, 2688), title(2, 14, [{ kind: "short" }])] });
    expect(screen.getByText("0:44:48")).toBeTruthy();
    expect(screen.getAllByText("Deutsch").length).toBe(2);
    expect(screen.getByText("Kurz")).toBeTruthy();
    expect(screen.getByText("2 Titel · 1 ausgewählt")).toBeTruthy();
  });

  it("markierte Titel sind abgewählt, normale ausgewählt", () => {
    render(TitleTable, { titles: [title(1, 2688), title(2, 14, [{ kind: "short" }])] });
    const boxes = screen.getAllByRole("checkbox") as HTMLInputElement[];
    expect(boxes[0]!.checked).toBe(true);
    expect(boxes[1]!.checked).toBe(false);
  });

  it("Klick auf die Checkbox ändert die Auswahl", async () => {
    const props = $state({ titles: [title(1, 2688), title(2, 2600)] });
    render(TitleTable, props);
    const box = screen.getByLabelText("Titel 2 auswählen") as HTMLInputElement;
    await fireEvent.click(box);
    expect(screen.getByText("2 Titel · 1 ausgewählt")).toBeTruthy();
    expect(props.titles[1]!.selected).toBe(false);
  });
});
