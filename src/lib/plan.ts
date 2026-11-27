import type { Assignment, Episode, ExtraKind } from "./types";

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

export function assignmentToValue(a: Assignment): string {
  switch (a.kind) {
    case "episodes":
      return `ep:${a.season}:${a.numbers.join("-")}`;
    case "extra":
      return `extra:${a.extra}`;
    case "movie":
      return "movie";
    case "ignore":
      return "ignore";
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
    case "episodes": {
      const first = a.numbers[0] ?? 0;
      const last = a.numbers[a.numbers.length - 1] ?? first;
      const code =
        a.numbers.length > 1
          ? `S${pad(a.season)}E${pad(first)}–E${pad(last)}`
          : `S${pad(a.season)}E${pad(first)}`;
      const titles = a.numbers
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
  }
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
  for (const k of Object.keys(EXTRA_LABELS) as ExtraKind[]) {
    opts.push(make({ kind: "extra", extra: k, name: "" }));
  }
  opts.push(make({ kind: "ignore" }));
  return opts;
}
