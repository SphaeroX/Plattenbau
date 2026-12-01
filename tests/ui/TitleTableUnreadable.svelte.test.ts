import { render, screen } from "@testing-library/svelte";
import { describe, expect, it } from "vitest";

import TitleTable from "../../src/lib/components/TitleTable.svelte";
import type { Title } from "../../src/lib/types";

function title(n: number): Title {
  return {
    number: n,
    input: { kind: "file", path: `D:\\Serie\\Folge 0${n}.mkv` },
    durationSecs: 2700,
    chapters: [],
    video: null,
    audio: [],
    subtitles: [],
    flags: [],
    selected: true,
  };
}

describe("TitleTable – nicht lesbare Titel", () => {
  it("zeigt sie ausgegraut an ihrer Position mit Begründung", () => {
    const props = $state({
      titles: [title(3), title(5)],
      unreadable: [
        {
          number: 4,
          name: "Folge 04.mkv",
          reason: "Die Datei ist beschädigt oder kein gültiges Videoformat.",
        },
      ],
    });
    render(TitleTable, props);
    expect(screen.getByText("2 Titel · 2 ausgewählt · 1 nicht lesbar")).toBeTruthy();
    const reason = screen.getByText("Die Datei ist beschädigt oder kein gültiges Videoformat.");
    const row = reason.closest("tr")!;
    expect(row.classList.contains("unreadable")).toBe(true);
    expect(row.textContent).toContain("Folge 04.mkv");
    const box = screen.getByLabelText("Titel 4 auswählen") as HTMLInputElement;
    expect(box.disabled).toBe(true);
    expect(box.checked).toBe(false);
    const rows = screen.getAllByRole("row").slice(1);
    expect(rows.map((r) => r.querySelector("td.mono")?.textContent)).toEqual(["03", "04", "05"]);
  });
});
