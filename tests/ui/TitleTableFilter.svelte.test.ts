import { fireEvent, render, screen } from "@testing-library/svelte";
import { describe, expect, it } from "vitest";

import TitleTable from "../../src/lib/components/TitleTable.svelte";
import type { Title, UnreadableTitle } from "../../src/lib/types";

function title(n: number, mins: number, selected = true): Title {
  return {
    number: n,
    input: { kind: "dvdTitle", path: "E:\\", title: n },
    durationSecs: mins * 60,
    chapters: [],
    video: null,
    audio: [],
    subtitles: [],
    flags: [],
    selected,
  };
}

const broken: UnreadableTitle = { number: 9, name: "Titel 9", reason: "kaputt" };

describe("TitleTable: Alle/Keine und Filter", () => {
  it("„Keine“ und „Alle“ wirken auf alle Titel, unlesbare bleiben aus", async () => {
    const props = $state({ titles: [title(1, 44), title(2, 3, false)], unreadable: [broken] });
    render(TitleTable, props);
    await fireEvent.click(screen.getByRole("button", { name: "Keine" }));
    expect(props.titles.map((t) => t.selected)).toEqual([false, false]);
    await fireEvent.click(screen.getByRole("button", { name: "Alle" }));
    expect(props.titles.map((t) => t.selected)).toEqual([true, true]);
    expect((screen.getByLabelText("Titel 9 auswählen") as HTMLInputElement).checked).toBe(false);
  });

  it("blendet nach Laufzeit aus; Alle/Keine wirken nur auf Sichtbare", async () => {
    const props = $state({
      titles: [title(1, 44, false), title(2, 3, false), title(3, 45, false)],
    });
    render(TitleTable, props);
    await fireEvent.input(screen.getByLabelText("Mindestens (min)"), { target: { value: "20" } });
    expect(screen.queryByLabelText("Titel 2 auswählen")).toBeNull();
    await fireEvent.click(screen.getByRole("button", { name: "Alle" }));
    expect(props.titles.map((t) => t.selected)).toEqual([true, false, true]);
  });

  it("warnt vor ausgeblendeten, aber ausgewählten Titeln und setzt zurück", async () => {
    const props = $state({ titles: [title(1, 44), title(2, 1.5)] });
    render(TitleTable, props);
    await fireEvent.click(screen.getByRole("button", { name: "Kurze ausblenden" }));
    expect(
      screen.getByRole("button", { name: "Kurze ausblenden" }).getAttribute("aria-pressed"),
    ).toBe("true");
    expect(screen.getByRole("status").textContent).toContain("1 ausgewählter Titel ausgeblendet");
    await fireEvent.click(screen.getByRole("button", { name: "Filter zurücksetzen" }));
    expect(screen.getByLabelText("Titel 2 auswählen")).toBeTruthy();
    expect(screen.queryByRole("status")).toBeNull();
  });

  it("der Filter lebt außerhalb der Tabelle weiter (bindbar)", async () => {
    const props = $state({
      titles: [title(1, 44), title(2, 44)],
      filter: {
        minMins: null,
        maxMins: null,
        hideDuplicates: true,
        hideShort: false,
        hidePlayAll: false,
      },
    });
    render(TitleTable, props);
    expect(screen.queryByLabelText("Titel 2 auswählen")).toBeNull();
  });
});
