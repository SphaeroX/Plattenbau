import { render, screen } from "@testing-library/svelte";
import { describe, expect, it } from "vitest";

import QueueView from "../../src/lib/components/QueueView.svelte";
import { itemLabel, phaseHint } from "../../src/lib/queue";
import type { Job, Title } from "../../src/lib/types";

// While a disc is read before an encode, nothing is in the archive yet: the
// view has to say so, or the missing series folder looks like an error.

const title = { number: 1, durationSecs: 1300 } as unknown as Title;

function job(status: Job["status"], extra: Partial<Job> = {}): Job {
  return {
    id: 3,
    label: "Marvel Disk Wars · Staffel 1 · Disc 1",
    fromDrive: true,
    items: [
      { title, range: null, output: "C:\\V\\Serien\\M\\extras\\Extra 1.mkv", episode: null },
      { title, range: null, output: "C:\\V\\Serien\\M\\extras\\Extra 2.mkv", episode: null },
      { title, range: null, output: "C:\\V\\Serien\\M\\extras\\Extra 3.mkv", episode: null },
    ],
    profile: { codec: "h265", container: "mkv" } as Job["profile"],
    metadata: null,
    status,
    readNext: 0,
    encodeNext: 0,
    staged: [null, null, null],
    itemPercent: 0,
    etaSecs: null,
    error: null,
    warnings: [],
    log: [],
    ...extra,
  };
}

const noop = () => {};

describe("Einlese-Phase", () => {
  it("erklärt beim Einlesen, wann die Dateien im Archiv erscheinen", () => {
    expect(phaseHint(job("reading"))).toMatch(/Arbeitsordner/);
    expect(phaseHint(job("reading"))).toMatch(/erst beim Kodieren/);
  });

  it("sagt nach dem Einlesen, dass die Disc frei ist", () => {
    expect(phaseHint(job("staged"))).toMatch(/Disc kann raus/);
  });

  it("schweigt bei verlustfreiem Export und beim Kodieren", () => {
    expect(phaseHint(job("reading", { profile: null }))).toBeNull();
    expect(phaseHint(job("encoding"))).toBeNull();
    expect(phaseHint(job("done"))).toBeNull();
  });

  it("zeigt eingelesene Titel als eingelesen, nicht als wartend", () => {
    const j = job("reading", { readNext: 2, itemPercent: 40 });
    expect(itemLabel(j, 0)).toBe("eingelesen");
    expect(itemLabel(j, 1)).toBe("eingelesen");
    expect(itemLabel(j, 2)).toBe("40 %");
    const s = job("staged", { readNext: 3 });
    expect(itemLabel(s, 0)).toBe("eingelesen");
    const e = job("encoding", { readNext: 3, encodeNext: 1, itemPercent: 10 });
    expect(itemLabel(e, 0)).toBe("fertig");
    expect(itemLabel(e, 1)).toBe("10 %");
    expect(itemLabel(e, 2)).toBe("eingelesen");
  });

  it("zeigt den Hinweis in der Warteschlange", () => {
    render(QueueView, {
      queue: { paused: false, jobs: [job("reading", { readNext: 1 })] },
      onPause: noop,
      onCancel: noop,
      onRemove: noop,
      onMove: noop,
      onRetry: noop,
    });
    expect(screen.getByText(/erst beim Kodieren/)).toBeTruthy();
    expect(screen.getAllByText("eingelesen").length).toBe(1);
  });
});
