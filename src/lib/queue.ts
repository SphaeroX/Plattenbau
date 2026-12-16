import type { IsoProgressData, Job, JobStatus, Queue } from "./types";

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

type Phase = "read" | "encode";

/** Film seconds of one item (a cut range counts, not the whole title). */
function itemSecs(j: Job, i: number): number {
  const it = j.items[i];
  if (!it) return 0;
  return it.range ? Math.max(it.range[1] - it.range[0], 0) : it.title.durationSecs;
}

const sumSecs = (j: Job, from: number) =>
  j.items.reduce((s, _, i) => (i >= from ? s + itemSecs(j, i) : s), 0);

const phaseOf = (j: Job): Phase | null =>
  j.status === "reading" ? "read" : j.status === "encoding" ? "encode" : null;

/**
 * Wall seconds per film second of the running title, from FFmpeg's
 * estimate for that title; `null` when it cannot be measured yet.
 */
function rate(j: Job): number | null {
  const phase = phaseOf(j);
  if (!phase || j.etaSecs === null) return null;
  const next = phase === "read" ? j.readNext : j.encodeNext;
  const left = itemSecs(j, next) * (1 - j.itemPercent / 100);
  return left > 0 ? j.etaSecs / left : null;
}

/** Film seconds still to go through each phase (incl. the running title). */
function remaining(j: Job): Record<Phase, number> {
  const cur = phaseOf(j);
  const partial = (next: number, phase: Phase) =>
    sumSecs(j, next) - (cur === phase ? itemSecs(j, next) * (j.itemPercent / 100) : 0);
  if (!isOpen(j)) return { read: 0, encode: 0 };
  return {
    read: needsStaging(j) ? partial(j.readNext, "read") : 0,
    encode: partial(j.encodeNext, "encode"),
  };
}

/**
 * Remaining time of the running phase over all titles of the job left in it:
 * the title FFmpeg reports plus the following titles at the same pace.
 */
export function jobEtaSecs(j: Job): number | null {
  const phase = phaseOf(j);
  const r = rate(j);
  if (!phase || r === null) return phase && j.etaSecs !== null ? j.etaSecs : null;
  return remaining(j)[phase] * r;
}

/**
 * Remaining time of the whole queue. Every phase uses the pace measured on a
 * running job; a phase nobody runs yet has no pace and is left out. Reading
 * (one drive) and encoding run side by side, so the longer one counts.
 */
export function overallEtaSecs(q: Queue): number | null {
  const pace: Partial<Record<Phase, number>> = {};
  for (const j of q.jobs) {
    const phase = phaseOf(j);
    const r = rate(j);
    if (phase && r !== null && pace[phase] === undefined) pace[phase] = r;
  }
  if (pace.read === undefined && pace.encode === undefined) return null;
  const total = { read: 0, encode: 0 };
  for (const j of q.jobs) {
    const left = remaining(j);
    total.read += left.read;
    total.encode += left.encode;
  }
  return Math.max(total.read * (pace.read ?? 0), total.encode * (pace.encode ?? 0));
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

const ISO_EXT = /\.iso$/i;
const EXTRA_DIRS = ["extras", "featurettes", "behind the scenes", "trailers"];

function trimmedPath(p: string): string {
  return p.replace(/[\\/]+$/, "");
}

function parentDir(p: string): string {
  const clean = trimmedPath(p);
  const i = Math.max(clean.lastIndexOf("/"), clean.lastIndexOf("\\"));
  if (i < 0) return "";
  return i === 0 ? clean.slice(0, 1) : clean.slice(0, i);
}

function baseName(p: string): string {
  const clean = trimmedPath(p);
  const i = Math.max(clean.lastIndexOf("/"), clean.lastIndexOf("\\"));
  return i < 0 ? clean : clean.slice(i + 1);
}

function joinPath(dir: string, name: string): string {
  if (!dir) return name;
  const sep = dir.includes("\\") && !dir.includes("/") ? "\\" : "/";
  return /[\\/]$/.test(dir) ? `${dir}${name}` : `${dir}${sep}${name}`;
}

/** Mirrors `archive::media_dir_for`: season/extras folders belong to the media folder. */
function mediaDirFor(output: string): string {
  const parent = parentDir(output);
  const name = baseName(parent).toLowerCase();
  if (name.startsWith("season ") || EXTRA_DIRS.includes(name)) return parentDir(parent);
  return parent;
}

function isBlurayBackup(j: Job): boolean {
  const input = j.items[0]?.title.input;
  if (input?.kind === "blurayTitle") return !ISO_EXT.test(input.path);
  return input?.kind === "makeMkvTitle";
}

/**
 * Folder to write as ISO for a finished job, or `null` when there is none:
 * the `.plattenbau-backup` folder of a Blu-ray backup, or the folder of a
 * finished Blu-ray folder job. ISOs, files and running jobs have none.
 */
export function isoSource(j: Job): string | null {
  if (j.status !== "done") return null;
  const output = j.items[0]?.output;
  if (j.backup) {
    if (!output || !isBlurayBackup(j)) return null;
    return joinPath(mediaDirFor(output), ".plattenbau-backup");
  }
  if (j.fromDrive) return null;
  const input = j.items[0]?.title.input;
  if (input?.kind !== "blurayTitle" || !input.path || ISO_EXT.test(input.path)) return null;
  return input.path;
}

/** Default ISO path: `<source folder>.iso` next to the source folder. */
export function isoDefaultTarget(source: string): string {
  return joinPath(parentDir(source), `${baseName(source)}.iso`);
}

export interface IsoExportState {
  jobId: number;
  running: boolean;
  progress: IsoProgressData | null;
  result: string | null;
  error: string | null;
}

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
