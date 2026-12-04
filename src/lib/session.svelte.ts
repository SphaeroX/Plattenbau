import { DEFAULT_PROFILE } from "./profiles";
import { NO_FILTER, type TitleFilter } from "./titleFilter";
import type {
  MatchPlan,
  MediaSelection,
  OutputProfile,
  Queue,
  Season,
  SourceAnalysis,
} from "./types";

export type Page = "newDisc" | "match" | "output" | "queue" | "settings";

/** App-wide UI state shared between pages (Svelte 5 runes). */
export const session = $state({
  page: "newDisc" as Page,
  light: false,
  analysis: null as SourceAnalysis | null,
  /** Archive root folder on the external drive. */
  targetDir: "",
  /** Series/movie folder: existing one found in the archive or typed by hand
   * (name below Serien/Filme or absolute path); "" = default name. */
  mediaDir: "",
  /** Series/movie chosen for the current source (Task_07). */
  selection: null as MediaSelection | null,
  /** Loaded season of the selected series (Task_08). */
  season: null as Season | null,
  /** Episodes of `season` whose title is not in the preferred language. */
  fallbackTitles: [] as number[],
  /** Confirmed title → episode plan (Task_08). */
  plan: null as MatchPlan | null,
  startEpisode: 1,
  /** Output format; `null` = lossless remux (Task_12). */
  profile: { ...DEFAULT_PROFILE } as OutputProfile | null,
  /** Mirror of the backend queue (Task_13). */
  queue: { jobs: [], paused: false } as Queue,
  /** Was the current source a drive? (staging before encoding) */
  fromDrive: false,
  /** Filter of the "Gefundene Titel" table; survives page changes (Task_38). */
  titleFilter: { ...NO_FILTER } as TitleFilter,
});

/** Forget the current source so the next disc can be read (queue keeps running). */
export function resetSource() {
  session.analysis = null;
  session.selection = null;
  session.mediaDir = "";
  session.season = null;
  session.fallbackTitles = [];
  session.plan = null;
  session.startEpisode = 1;
  session.fromDrive = false;
}
