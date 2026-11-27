import type { Job, JobStatus, Queue } from "./types";

const LABELS: Record<JobStatus, string> = {
  waiting: "Wartet",
  reading: "Einlesen",
  staged: "Eingelesen",
  encoding: "Kodieren",
  done: "Fertig",
  failed: "Fehler",
  cancelled: "Abgebrochen",
};

export function statusLabel(s: JobStatus): string {
  return LABELS[s];
}

const needsStaging = (j: Job) => j.fromDrive && j.profile !== null;

/** Mirrors `Job::percent` in the core. */
export function jobPercent(j: Job): number {
  const n = Math.max(j.items.length, 1);
  const cur = j.itemPercent / 100;
  switch (j.status) {
    case "done":
      return 100;
    case "reading":
      return ((j.readNext + cur) / n) * 50;
    case "staged":
      return 50;
    case "encoding": {
      const p = (j.encodeNext + cur) / n;
      return needsStaging(j) ? 50 + p * 50 : p * 100;
    }
    default:
      return needsStaging(j) ? (j.readNext / n) * 50 : (j.encodeNext / n) * 100;
  }
}

export function overallPercent(q: Queue): number {
  if (q.jobs.length === 0) return 0;
  return q.jobs.reduce((s, j) => s + jobPercent(j), 0) / q.jobs.length;
}

/** State of one item for the list: done / current / waiting. */
export function itemState(j: Job, i: number): "done" | "current" | "waiting" {
  if (j.status === "done") return "done";
  const next = j.status === "reading" ? j.readNext : j.encodeNext;
  if (i < next) return j.status === "reading" ? "waiting" : "done";
  if (i === next && (j.status === "encoding" || j.status === "reading")) return "current";
  return "waiting";
}

export const fileName = (p: string) => p.split(/[\\/]/).pop() ?? p;
