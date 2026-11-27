import { fireEvent, render, screen } from "@testing-library/svelte";
import { describe, expect, it } from "vitest";

import TrackPicker from "../../src/lib/components/TrackPicker.svelte";
import type { Title } from "../../src/lib/types";

function title(): Title {
  return {
    number: 1,
    input: { kind: "dvdTitle", path: "E:\\", title: 1 },
    durationSecs: 2688,
    chapters: [],
    video: null,
    audio: [
      { streamIndex: 1, codec: "ac3", lang: "ger", channels: 2, title: null },
      { streamIndex: 2, codec: "ac3", lang: "eng", channels: 6, title: null },
      { streamIndex: 3, codec: "ac3", lang: "eng", channels: 2, title: "Commentary" },
    ],
    subtitles: [
      { streamIndex: 4, codec: "dvd_subtitle", lang: "ger", forced: false, title: null },
      { streamIndex: 5, codec: "dvd_subtitle", lang: "fre", forced: false, title: null },
    ],
    flags: [],
    selected: true,
    tracks: { audio: [1, 2], subtitles: [4], defaultAudio: 1, forcedSubtitles: [] },
  };
}

describe("TrackPicker", () => {
  it("zeigt Spuren mit Sprache, Kanälen, Standard und Auswahl", () => {
    const props = $state({ titles: [title()] });
    render(TrackPicker, props);
    expect(screen.getByLabelText("Deutsch · AC3 2.0")).toBeTruthy();
    expect((screen.getByLabelText("English · AC3 5.1") as HTMLInputElement).checked).toBe(true);
    expect(
      (screen.getByLabelText("English · AC3 2.0 · Commentary") as HTMLInputElement).checked,
    ).toBe(false);
    expect((screen.getByLabelText("Français · DVD-Untertitel") as HTMLInputElement).checked).toBe(
      false,
    );
    expect(screen.getByText("Standard")).toBeTruthy();
  });

  it("Änderungen gelten für alle Titel der Quelle", async () => {
    const props = $state({ titles: [title(), { ...title(), number: 2 }] });
    render(TrackPicker, props);
    await fireEvent.click(screen.getByLabelText("Français · DVD-Untertitel"));
    await fireEvent.click(screen.getByLabelText("English · AC3 5.1"));
    for (const t of props.titles) {
      expect(t.tracks!.subtitles).toEqual([4, 5]);
      expect(t.tracks!.audio).toEqual([1]);
    }
  });

  it("die erste Tonspur wird Standard, wenn die bisherige abgewählt wird", async () => {
    const props = $state({ titles: [title()] });
    render(TrackPicker, props);
    await fireEvent.click(screen.getByLabelText("Deutsch · AC3 2.0"));
    expect(props.titles[0]!.tracks!.defaultAudio).toBe(2);
  });
});
