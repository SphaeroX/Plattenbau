import { fireEvent, render, screen } from "@testing-library/svelte";
import { describe, expect, it } from "vitest";

import TitleTable from "../../src/lib/components/TitleTable.svelte";
import type { Title } from "../../src/lib/types";

function title(n: number): Title {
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
  } as Title;
}

const filler = {
  number: 9,
  name: "Titel 9",
  reason: "Leerer Titel (0,5 s, Fülldaten der Disc). Kein Inhalt, nichts zu sichern.",
};

describe("TitleTable – leere Fülltitel", () => {
  it("zeigt sie neutral als „Leer“, nicht als Fehler", () => {
    const props = $state({ titles: [title(8), title(10)], empty: [filler] });
    render(TitleTable, props);
    expect(screen.getByText("2 Titel · 2 ausgewählt · 1 leer")).toBeTruthy();
    const row = screen.getByText(filler.reason).closest("tr")!;
    expect(row.classList.contains("empty")).toBe(true);
    const chip = row.querySelector(".chip")!;
    expect(chip.textContent).toBe("Leer");
    expect(chip.classList.contains("bad")).toBe(false);
    expect(screen.queryByText("Nicht lesbar")).toBeNull();
    const rows = screen.getAllByRole("row").slice(1);
    expect(rows.map((r) => r.querySelector("td.mono")?.textContent)).toEqual(["08", "09", "10"]);
  });

  it("„Kurze ausblenden“ blendet sie aus", async () => {
    const props = $state({ titles: [title(8)], empty: [filler] });
    render(TitleTable, props);
    await fireEvent.click(screen.getByRole("button", { name: "Kurze ausblenden" }));
    expect(screen.queryByText(filler.reason)).toBeNull();
  });
});
