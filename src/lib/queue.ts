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

const isOpen = (j: Job) => j.status !== "done" && j.status !== "failed" && j.status !== "cancelled";

/** Mirrors `Queue::overall_percent`: open jobs and jobs of the current round. */
export function overallPercent(q: Queue): number {
  const round = q.jobs.filter((j) => isOpen(j) || !j.earlierRound);
  if (round.length === 0) return 0;
  return round.reduce((s, j) => s + jobPercent(j), 0) / round.length;
}

/** State of one item for the list: done / current / waiting. */
export function itemState(j: Job, i: number): "done" | "current" | "waiting" {
  if (j.status === "done") return "done";
  const next = j.status === "reading" ? j.readNext : j.encodeNext;
  if (i < next) return j.status === "reading" ? "waiting" : "done";
  if (i === next && (j.status === "encoding" || j.status === "reading")) return "current";
  return "waiting";
}

/** Text next to one item: also says which titles are already read. */
export function itemLabel(j: Job, i: number): string {
  const st = itemState(j, i);
  if (st === "done") return "fertig";
  if (st === "current") return `${Math.round(j.itemPercent)} %`;
  return needsStaging(j) && i < j.readNext ? "eingelesen" : "wartet";
}

/**
 * Before an encode the disc is read into the work folder first; the archive
 * (and the series folder) only gets the files when they are encoded.
 */
export function phaseHint(j: Job): string | null {
  if (!needsStaging(j)) return null;
  if (j.status === "reading")
    return "Die Disc wird in den Arbeitsordner eingelesen. Die Dateien erscheinen erst beim Kodieren im Archiv.";
  if (j.status === "staged")
    return "Eingelesen – die Disc kann raus. Die Dateien erscheinen beim Kodieren im Archiv.";
  return null;
}

export const fileName = (p: string) => p.split(/[\\/]/).pop() ?? p;

/** Newest jobs first (Task_39). Display only: the queue still runs first in, first out. */
export function displayOrder(jobs: Job[]): Job[] {
  return [...jobs].reverse();
}

/** Finished jobs fold to one line unless the user opened them. */
export function isCollapsed(j: Job, expanded: ReadonlySet<number>): boolean {
  return j.status === "done" && !expanded.has(j.id);
}

export interface Activity {
  /** "Kodieren · Doctor Who …" or "2 Aufträge in Arbeit". */
  label: string;
  /** 0..100, rounded; average of the running jobs. */
  percent: number;
  /** Jobs still waiting (including read and waiting for an encode slot). */
  waiting: number;
}

/** What the sidebar shows while the queue works (Task_40); `null` when idle. */
export function activitySummary(q: Queue): Activity | null {
  const running = q.jobs.filter((j) => j.status === "reading" || j.status === "encoding");
  if (running.length === 0) return null;
  const percent = Math.round(running.reduce((s, j) => s + jobPercent(j), 0) / running.length);
  const label =
    running.length === 1
      ? `${statusLabel(running[0]!.status)} · ${running[0]!.label}`
      : `${running.length} Aufträge in Arbeit`;
  const waiting = q.jobs.filter((j) => j.status === "waiting" || j.status === "staged").length;
  return { label, percent, waiting };
}
