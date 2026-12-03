import { describe, expect, it } from "vitest";

import {
  NO_FILTER,
  applyFilter,
  filterActive,
  hiddenSelected,
  type TitleFilter,
} from "../../src/lib/titleFilter";
import type { Title } from "../../src/lib/types";

function title(n: number, mins: number, patch: Partial<Title> = {}): Title {
  return {
    number: n,
    input: { kind: "dvdTitle", path: "E:\\", title: n },
    durationSecs: mins * 60,
    chapters: [],
    video: null,
    audio: [{ streamIndex: 1, codec: "ac3", lang: "ger", channels: 2, title: null }],
    subtitles: [],
    flags: [],
    selected: true,
    ...patch,
  };
}

const f = (patch: Partial<TitleFilter>): TitleFilter => ({ ...NO_FILTER, ...patch });
const visible = (titles: Title[], filter: TitleFilter) => [...applyFilter(titles, filter)].sort();

describe("titleFilter", () => {
  it("ohne Filter ist alles sichtbar, auch eine leere Liste", () => {
    expect(visible([title(1, 44), title(2, 1)], NO_FILTER)).toEqual([1, 2]);
    expect(applyFilter([], NO_FILTER).size).toBe(0);
    expect(filterActive(NO_FILTER)).toBe(false);
  });

  it("Laufzeit min/max mit inklusiven Grenzen", () => {
    const titles = [title(1, 19.5), title(2, 20), title(3, 44), title(4, 60), title(5, 61)];
    expect(visible(titles, f({ minMins: 20, maxMins: 60 }))).toEqual([2, 3, 4]);
    expect(visible(titles, f({ minMins: 45 }))).toEqual([4, 5]);
    expect(visible(titles, f({ maxMins: 20 }))).toEqual([1, 2]);
    expect(filterActive(f({ minMins: 20 }))).toBe(true);
  });

  it("doppelte Längen: nur der erste von gleich langen Titeln mit gleichen Spuren", () => {
    const titles = [
      title(1, 44),
      title(2, 44, { durationSecs: 44 * 60 + 1.5 }),
      title(3, 44, { audio: [] }), // other tracks: not a duplicate
      title(4, 30, { flags: [{ kind: "duplicate", of: 9 }] }),
    ];
    expect(visible(titles, f({ hideDuplicates: true }))).toEqual([1, 3]);
  });

  it("kurze Titel und Alle-abspielen-Titel", () => {
    const titles = [
      title(1, 22),
      title(2, 22),
      title(3, 22),
      title(4, 66), // play all, not flagged
      title(5, 1.5),
      title(6, 30, { flags: [{ kind: "short" }] }),
      title(7, 90, { flags: [{ kind: "playAll" }] }),
    ];
    expect(visible(titles, f({ hideShort: true }))).toEqual([1, 2, 3, 4, 7]);
    expect(visible(titles, f({ hidePlayAll: true }))).toEqual([1, 2, 3, 5, 6]);
  });

  it("Filter lassen sich kombinieren", () => {
    const titles = [title(1, 44), title(2, 44), title(3, 5), title(4, 120)];
    expect(visible(titles, f({ minMins: 20, maxMins: 60, hideDuplicates: true }))).toEqual([1]);
  });

  it("zählt ausgewählte, aber ausgeblendete Titel", () => {
    const titles = [title(1, 44), title(2, 5), title(3, 3, { selected: false })];
    expect(hiddenSelected(titles, applyFilter(titles, f({ minMins: 20 })))).toBe(1);
  });
});

describe("Play-All bei bekannter Disc-Struktur", () => {
  it("verlässt sich nur auf das Flag, nicht auf die Summenregel", () => {
    const titles = [
      title(1, 22),
      title(2, 22),
      title(3, 22),
      // 66 min, the sum of the episodes, but the disc structure says: own special.
      title(4, 66, { structureKnown: true }),
    ];
    expect(visible(titles, f({ hidePlayAll: true }))).toEqual([1, 2, 3, 4]);
  });
});
