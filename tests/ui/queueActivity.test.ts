import { describe, expect, it } from "vitest";

import { activitySummary, overallPercent } from "../../src/lib/queue";
import type { Job, Queue, Title } from "../../src/lib/types";

const title = { number: 1, durationSecs: 60 } as unknown as Title;

function job(id: number, status: Job["status"], patch: Partial<Job> = {}): Job {
  return {
    id,
    label: `Doctor Who · Disc ${id}`,
    fromDrive: false,
    items: [
      { title, range: null, output: "a.mkv", episode: null },
      { title, range: null, output: "b.mkv", episode: null },
    ],
    profile: null,
    metadata: null,
    status,
    readNext: 0,
    encodeNext: 0,
    staged: [null, null],
    itemPercent: 0,
    etaSecs: null,
    error: null,
    warnings: [],
    log: [],
    ...patch,
  };
}

const q = (...jobs: Job[]): Queue => ({ paused: false, jobs });

describe("activitySummary", () => {
  it("Leerlauf, nur Fertige oder nur Fehler: nichts anzeigen", () => {
    expect(activitySummary(q())).toBeNull();
    expect(activitySummary(q(job(1, "done"), job(2, "failed")))).toBeNull();
  });

  it("ein Auftrag kodiert", () => {
    const s = activitySummary(q(job(1, "encoding", { encodeNext: 1, itemPercent: 50 })));
    expect(s).toEqual({ label: "Kodieren · Doctor Who · Disc 1", percent: 75, waiting: 0 });
  });

  it("Einlesen von der Disc", () => {
    const s = activitySummary(
      q(
        job(1, "reading", {
          fromDrive: true,
          profile: { codec: "h265" } as Job["profile"],
          readNext: 1,
        }),
      ),
    );
    expect(s?.label).toBe("Einlesen · Doctor Who · Disc 1");
    expect(s?.percent).toBe(25);
  });

  it("mehrere Aufträge: Gesamt der laufenden, wartende gezählt", () => {
    const s = activitySummary(
      q(
        job(1, "encoding", { encodeNext: 1 }), // 50 %
        job(2, "encoding"), // 0 %
        job(3, "waiting"),
        job(4, "staged"),
        job(5, "done"),
      ),
    );
    expect(s).toEqual({ label: "2 Aufträge in Arbeit", percent: 25, waiting: 2 });
  });
});

describe("overallPercent", () => {
  it("zählt nur Aufträge des laufenden Durchgangs", () => {
    const queue = q(
      job(1, "done", { earlierRound: true }),
      job(2, "done", { earlierRound: true }),
      job(3, "encoding", { encodeNext: 1 }),
    );
    expect(overallPercent(queue)).toBe(50);
  });

  it("ohne Angabe zählen alle Aufträge wie bisher", () => {
    expect(overallPercent(q(job(1, "done"), job(2, "waiting")))).toBe(50);
  });

  it("nichts im Durchgang: 0 %", () => {
    expect(overallPercent(q(job(1, "done", { earlierRound: true })))).toBe(0);
  });
});
