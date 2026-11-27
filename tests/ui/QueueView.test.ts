import { fireEvent, render, screen } from "@testing-library/svelte";
import { describe, expect, it, vi } from "vitest";

import QueueView from "../../src/lib/components/QueueView.svelte";
import { jobPercent, statusLabel } from "../../src/lib/queue";
import type { Job, Queue, Title } from "../../src/lib/types";

const title = { number: 1, durationSecs: 2700 } as unknown as Title;

function job(id: number, status: Job["status"], extra: Partial<Job> = {}): Job {
  return {
    id,
    label: `Doctor Who (2005) · Staffel 1 · Disc ${id}`,
    fromDrive: true,
    items: [
      { title, range: null, output: "F:\\A\\S01E01 - Rose.mkv", episode: null },
      { title, range: null, output: "F:\\A\\S01E02 - Ende.mkv", episode: null },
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
    ...extra,
  };
}

describe("queue helpers", () => {
  it("beschriftet Status", () => {
    expect(statusLabel("encoding")).toBe("Kodieren");
    expect(statusLabel("reading")).toBe("Einlesen");
    expect(statusLabel("failed")).toBe("Fehler");
  });
  it("berechnet Fortschritt je Job", () => {
    expect(jobPercent(job(1, "done"))).toBe(100);
    expect(jobPercent(job(1, "encoding", { encodeNext: 1, itemPercent: 50 }))).toBe(75);
  });
});

describe("QueueView", () => {
  const queue: Queue = {
    paused: false,
    jobs: [
      job(1, "encoding", { encodeNext: 1, itemPercent: 50, etaSecs: 130 }),
      job(2, "failed", { error: "FFmpeg meldet einen Fehler: kaputt" }),
    ],
  };
  const noop = () => {};

  it("zeigt Jobs mit Status, Dateien, Fortschritt und Fehler", () => {
    render(QueueView, {
      queue,
      onPause: noop,
      onCancel: noop,
      onRemove: noop,
      onMove: noop,
      onRetry: noop,
    });
    expect(screen.getByText("Kodieren")).toBeTruthy();
    expect(screen.getAllByText("S01E02 - Ende.mkv").length).toBe(2);
    expect(screen.getByText(/Gesamt: 38 %/)).toBeTruthy();
    expect(screen.getByText(/kaputt/)).toBeTruthy();
    expect(screen.getAllByText(/Restzeit ca. 2 min/).length).toBe(2);
  });

  it("Knöpfe rufen die Aktionen auf", async () => {
    const onPause = vi.fn();
    const onCancel = vi.fn();
    const onRetry = vi.fn();
    render(QueueView, {
      queue,
      onPause,
      onCancel,
      onRemove: noop,
      onMove: noop,
      onRetry,
    });
    await fireEvent.click(screen.getByRole("button", { name: "Pausieren" }));
    expect(onPause).toHaveBeenCalledWith(true);
    await fireEvent.click(screen.getByRole("button", { name: "Job 1 abbrechen" }));
    expect(onCancel).toHaveBeenCalledWith(1);
    await fireEvent.click(screen.getByRole("button", { name: "Job 2 erneut versuchen" }));
    expect(onRetry).toHaveBeenCalledWith(2);
  });

  it("leere Warteschlange", () => {
    render(QueueView, {
      queue: { paused: false, jobs: [] },
      onPause: noop,
      onCancel: noop,
      onRemove: noop,
      onMove: noop,
      onRetry: noop,
    });
    expect(screen.getByText(/Die Warteschlange ist leer/)).toBeTruthy();
  });

  it("zeigt ohne laufenden Job keinen Restzeit-Platzhalter", () => {
    render(QueueView, {
      queue: { paused: false, jobs: [job(1, "done")] },
      onPause: noop,
      onCancel: noop,
      onRemove: noop,
      onMove: noop,
      onRetry: noop,
    });
    expect(screen.queryByText(/Restzeit wird berechnet/)).toBeNull();
    expect(screen.getByText(/nichts in Arbeit/)).toBeTruthy();
  });

  it("zeigt das Job-Protokoll", () => {
    render(QueueView, {
      queue: {
        paused: false,
        jobs: [job(1, "done", { log: ["Schreiben Titel 1 → F:\\A\\x.mkv", "  fertig nach 12 s"] })],
      },
      onPause: noop,
      onCancel: noop,
      onRemove: noop,
      onMove: noop,
      onRetry: noop,
    });
    expect(screen.getByText("Protokoll")).toBeTruthy();
    expect(screen.getByText(/fertig nach 12 s/)).toBeTruthy();
  });
});
