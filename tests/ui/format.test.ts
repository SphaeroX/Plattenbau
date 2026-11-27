import { describe, expect, it } from "vitest";

import { formatDuration, langName, langList, flagLabel } from "../../src/lib/format";

describe("formatDuration", () => {
  it("formatiert Stunden, Minuten, Sekunden", () => {
    expect(formatDuration(2688.48)).toBe("0:44:48");
    expect(formatDuration(10727)).toBe("2:58:47");
    expect(formatDuration(14)).toBe("0:00:14");
  });
  it("behandelt ungültige Werte", () => {
    expect(formatDuration(Number.NaN)).toBe("–");
  });
});

describe("Sprachen", () => {
  it("übersetzt ISO-Codes in lesbare Namen", () => {
    expect(langName("ger")).toBe("Deutsch");
    expect(langName("eng")).toBe("English");
    expect(langName("und")).toBe("Unbekannt");
    expect(langName("xyz")).toBe("xyz");
  });
  it("listet eindeutige Sprachen", () => {
    expect(langList(["ger", "eng", "ger"])).toBe("Deutsch, English");
    expect(langList([])).toBe("–");
  });
});

describe("flagLabel", () => {
  it("beschriftet Markierungen", () => {
    expect(flagLabel({ kind: "short" })).toBe("Kurz");
    expect(flagLabel({ kind: "playAll" })).toBe("Play-All");
    expect(flagLabel({ kind: "duplicate", of: 2 })).toBe("Doppelt (wie Titel 2)");
  });
});
