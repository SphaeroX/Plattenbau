import { describe, expect, it } from "vitest";

import { previewName, renderTemplate, templateError } from "../../src/lib/naming";

describe("renderTemplate (Spiegel von naming::render_template)", () => {
  it("füllt Platzhalter wie der Kern", () => {
    expect(
      renderTemplate("{serie} ({jahr}) - S{staffel:02}E{episode:02} - {titel}", {
        show: "Doctor Who",
        year: 2005,
        season: 1,
        episodes: [1],
        title: "Rose",
      }),
    ).toBe("Doctor Who (2005) - S01E01 - Rose");
  });

  it("Doppelfolgen und fehlendes Jahr", () => {
    expect(
      renderTemplate("{serie} ({jahr}) - S{staffel:02}E{episode:02} - {titel}", {
        show: "Sherlock",
        year: null,
        season: 2,
        episodes: [3, 4],
        title: "",
      }),
    ).toBe("Sherlock - S02E03-E04");
  });

  it("prüft Platzhalter", () => {
    expect(templateError("{serie} {unbekannt}")).toMatch(/Unbekannter Platzhalter/);
    expect(templateError("")).toMatch(/leer/);
    expect(templateError("{serie} S{staffel:02}")).toBeNull();
  });

  it("Beispielvorschau für Serien und Filme", () => {
    expect(
      previewName({
        seriesTemplate: "{serie} ({jahr}) - S{staffel:02}E{episode:02} - {titel}",
        movieTemplate: "{titel} ({jahr})",
        seriesDir: "Serien",
        moviesDir: "Filme",
      }),
    ).toEqual({
      series: "Serien\\Doctor Who (2005)\\Season 01\\Doctor Who (2005) - S01E01 - Rose.mkv",
      movie: "Filme\\Beispielfilm (2010)\\Beispielfilm (2010).mkv",
    });
  });
  it("Vorschau ohne Jahr im Ordnernamen", () => {
    const p = previewName({
      seriesTemplate: "{serie} - S{staffel:02}E{episode:02}",
      movieTemplate: "{titel}",
      seriesDir: "Serien",
      moviesDir: "Filme",
      folderYear: false,
    });
    expect(p.series).toBe("Serien\\Doctor Who\\Season 01\\Doctor Who - S01E01.mkv");
    expect(p.movie).toBe("Filme\\Beispielfilm\\Beispielfilm.mkv");
  });
});
