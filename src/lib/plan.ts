import type { Assignment, Episode, ExtraKind, PlanItem } from "./types";

const pad = (n: number) => String(n).padStart(2, "0");

export const EXTRA_LABELS: Record<ExtraKind, string> = {
  featurette: "Featurette",
  behindTheScenes: "Hinter den Kulissen",
  trailer: "Trailer",
  other: "Sonstiges",
};

/** Same threshold as `plattenbau_core::matching::CONFIDENT`. */
export function isConfident(c: number): boolean {
  return c >= 0.7;
}

/** Dropdown value for "episode, number typed by hand". */
export const MANUAL_EPISODE = "ep:manual";

export function assignmentToValue(a: Assignment): string {
  switch (a.kind) {
    case "episodes":
    case "namedEpisodes":
      return `ep:${a.season}:${a.numbers.join("-")}`;
    case "extra":
      return `extra:${a.extra}`;
    case "movie":
      return "movie";
    case "ignore":
      return "ignore";
    case "unreadable":
      return "unreadable";
  }
}

export function valueToAssignment(value: string, season: number, extraName: string): Assignment {
  if (value === "movie") return { kind: "movie" };
  if (value === "ignore") return { kind: "ignore" };
  if (value.startsWith("extra:")) {
    return { kind: "extra", extra: value.slice(6) as ExtraKind, name: extraName };
  }
  const [, s, nums] = value.split(":");
  return {
    kind: "episodes",
    season: Number(s ?? season),
    numbers: (nums ?? "").split("-").map(Number),
  };
}

export function assignmentLabel(a: Assignment, episodes: Episode[]): string {
  switch (a.kind) {
    case "episodes":
    case "namedEpisodes": {
      const first = a.numbers[0] ?? 0;
      const last = a.numbers[a.numbers.length - 1] ?? first;
      const code =
        a.numbers.length > 1
          ? `S${pad(a.season)}E${pad(first)}–E${pad(last)}`
          : `S${pad(a.season)}E${pad(first)}`;
      const titles =
        a.kind === "namedEpisodes" && a.title.trim()
          ? [a.title.trim()]
          : a.numbers
              .map((n) => episodes.find((e) => e.season === a.season && e.number === n)?.title)
              .filter((t): t is string => !!t);
      return titles.length > 0 ? `${code} · ${titles.join(" / ")}` : code;
    }
    case "extra":
      return `Extra · ${EXTRA_LABELS[a.extra]}`;
    case "movie":
      return "Film";
    case "ignore":
      return "Ignorieren";
    case "unreadable":
      return "Nicht lesbar";
  }
}

/** Typed title: episodes ↔ namedEpisodes (empty = back to metadata title); extras get the name. */
export function withCustomTitle(a: Assignment, title: string): Assignment {
  switch (a.kind) {
    case "episodes":
    case "namedEpisodes":
      return title.trim()
        ? { kind: "namedEpisodes", season: a.season, numbers: [...a.numbers], title }
        : { kind: "episodes", season: a.season, numbers: [...a.numbers] };
    case "extra":
      return { ...a, name: title };
    default:
      return a;
  }
}

/** Set the (first) episode number by hand; double episodes stay consecutive. */
export function withEpisodeNumber(a: Assignment, first: number): Assignment {
  if (a.kind !== "episodes" && a.kind !== "namedEpisodes") return a;
  const numbers = a.numbers.map((_, i) => first + i);
  return { ...a, numbers };
}

/** Number after the last episode before position `index` (1 if none). */
export function nextEpisodeNumber(items: PlanItem[], index: number): number {
  for (let i = index - 1; i >= 0; i--) {
    const a = items[i]?.assignment;
    if (a && (a.kind === "episodes" || a.kind === "namedEpisodes") && a.numbers.length > 0) {
      return a.numbers[a.numbers.length - 1]! + 1;
    }
  }
  return 1;
}

export interface Option {
  value: string;
  label: string;
}

/** Dropdown entries: every episode, every consecutive pair, extras, (film), ignore. */
export function assignmentOptions(episodes: Episode[], season: number, movie: boolean): Option[] {
  const eps = episodes.filter((e) => e.season === season).sort((a, b) => a.number - b.number);
  const make = (a: Assignment): Option => ({
    value: assignmentToValue(a),
    label: assignmentLabel(a, eps),
  });
  const opts: Option[] = [];
  if (movie) opts.push(make({ kind: "movie" }));
  for (const e of eps) opts.push(make({ kind: "episodes", season, numbers: [e.number] }));
  for (let i = 0; i + 1 < eps.length; i++) {
    opts.push(make({ kind: "episodes", season, numbers: [eps[i]!.number, eps[i + 1]!.number] }));
  }
  if (!movie) opts.push({ value: MANUAL_EPISODE, label: "Episode (Nummer von Hand)" });
  for (const k of Object.keys(EXTRA_LABELS) as ExtraKind[]) {
    opts.push(make({ kind: "extra", extra: k, name: "" }));
  }
  opts.push(make({ kind: "ignore" }));
  return opts;
}
