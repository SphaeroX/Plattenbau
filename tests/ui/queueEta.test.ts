import { render, screen } from "@testing-library/svelte";
import { describe, expect, it } from "vitest";

import QueueView from "../../src/lib/components/QueueView.svelte";
import { jobEtaSecs, overallEtaSecs } from "../../src/lib/queue";
import type { Job, JobItem, Queue, Title } from "../../src/lib/types";

const item = (secs: number, range: [number, number] | null = null): JobItem => ({
  title: { number: 1, durationSecs: secs } as unknown as Title,
  range,
  output: "x.mkv",
  episode: null,
});

function job(id: number, status: Job["status"], patch: Partial<Job> = {}): Job {
  return {
    id,
    label: `Two and a Half Men · Disc ${id}`,
    fromDrive: true,
    items: [item(600), item(600), item(600)],
    profile: { codec: "h265", container: "mkv" } as unknown as Job["profile"],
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
    ...patch,
  };
}

const q = (...jobs: Job[]): Queue => ({ paused: false, jobs });

// Title 2 of 3 is half read in 100 s left: 300 s of film take 100 s.
const reading = () => job(1, "reading", { readNext: 1, itemPercent: 50, etaSecs: 100 });

describe("jobEtaSecs", () => {
  it("rechnet die restlichen Titel mit dem Tempo des laufenden hoch", () => {
    expect(jobEtaSecs(reading())).toBeCloseTo(300);
  });

  it("berücksichtigt Ausschnitte (range) statt der ganzen Titellänge", () => {
    const j = reading();
    j.items[2] = item(600, [0, 300]);
    expect(jobEtaSecs(j)).toBeCloseTo(200);
  });

  it("ohne laufenden Titel oder ohne Messwert: unbekannt", () => {
    expect(jobEtaSecs(job(1, "waiting"))).toBeNull();
    expect(jobEtaSecs(job(1, "reading", { etaSecs: null }))).toBeNull();
  });

  it("letzter Titel: genau die Restzeit des Titels", () => {
    expect(jobEtaSecs(job(1, "encoding", { encodeNext: 2, itemPercent: 50, etaSecs: 130 }))).toBe(
      130,
    );
  });
});

describe("overallEtaSecs", () => {
  it("zählt wartende Discs mit dem gemessenen Einlesetempo dazu", () => {
    // 300 s for job 1, then 3 × 600 s of film at a third → 600 s.
    expect(overallEtaSecs(q(reading(), job(2, "waiting")))).toBeCloseTo(900);
  });

  it("ignoriert fertige, fehlgeschlagene und abgebrochene Jobs", () => {
    expect(
      overallEtaSecs(q(reading(), job(2, "done"), job(3, "failed"), job(4, "cancelled"))),
    ).toBeCloseTo(300);
  });

  it("Einlesen und Kodieren laufen gleichzeitig: der längere Strang zählt", () => {
    // Encode: 1.5 titles left at 1 s per film second → 900 s; read: 300 s.
    const enc = job(2, "encoding", {
      readNext: 3,
      encodeNext: 1,
      itemPercent: 50,
      etaSecs: 300,
    });
    expect(overallEtaSecs(q(reading(), enc))).toBeCloseTo(900 + 1800);
  });

  it("nichts läuft: unbekannt", () => {
    expect(overallEtaSecs(q(job(1, "waiting")))).toBeNull();
  });
});

describe("QueueView Restzeit", () => {
  it("zeigt Gesamt- und Job-Restzeit über alle Titel", () => {
    const noop = () => {};
    render(QueueView, {
      queue: q(reading(), job(2, "waiting")),
      onPause: noop,
      onCancel: noop,
      onRemove: noop,
      onMove: noop,
      onRetry: noop,
    });
    expect(screen.getByText(/Restzeit ca. 15 min/)).toBeTruthy();
    expect(screen.getByText(/Restzeit ca. 5 min/)).toBeTruthy();
  });
});
