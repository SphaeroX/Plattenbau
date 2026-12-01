/** Mirrors `plattenbau_core::ffmpeg::FfmpegStatus` (serde camelCase). */
export interface FfmpegStatusData {
  found: boolean;
  version: string | null;
  dvdVideo: boolean;
  /** CSS decryption (libdvdcss) available. */
  css: boolean;
  hardwareEncoders: string[];
  error: string | null;
}

export type TitleInput =
  { kind: "dvdTitle"; path: string; title: number } | { kind: "file"; path: string };

export interface Chapter {
  startSecs: number;
  endSecs: number;
  title: string | null;
}

export interface VideoInfo {
  codec: string;
  width: number;
  height: number;
  displayAspect: string | null;
  sampleAspect: string | null;
  fps: number;
  interlaced: boolean | null;
}

export interface AudioTrack {
  streamIndex: number;
  codec: string;
  lang: string;
  channels: number;
  title: string | null;
}

export interface SubtitleTrack {
  streamIndex: number;
  codec: string;
  lang: string;
  forced: boolean;
  title: string | null;
}

export type TitleFlag = { kind: "short" } | { kind: "duplicate"; of: number } | { kind: "playAll" };

/** Mirrors `plattenbau_core::source::Title`. */
export interface Title {
  number: number;
  input: TitleInput;
  durationSecs: number;
  chapters: Chapter[];
  video: VideoInfo | null;
  audio: AudioTrack[];
  subtitles: SubtitleTrack[];
  flags: TitleFlag[];
  selected: boolean;
  /** `null` = keep all tracks. */
  tracks?: TrackSelection | null;
  /** libdvdcss method that succeeded for this title (`null` = default). */
  cssMethod?: "key" | "title" | null;
}

/** Mirrors `plattenbau_core::tracks::TrackSelection`. */
export interface TrackSelection {
  audio: number[];
  subtitles: number[];
  defaultAudio: number | null;
  forcedSubtitles: number[];
}

/** Mirrors `plattenbau_core::source::SourceAnalysis`. */
export interface SourceAnalysis {
  kind: "dvd" | "iso" | "files";
  name: string;
  path: string;
  titles: Title[];
  warnings: string[];
  /** Titles/files that could not be read (shown greyed out with the reason). */
  unreadable?: UnreadableTitle[];
}

/** Mirrors `plattenbau_core::source::UnreadableTitle`. */
export interface UnreadableTitle {
  number: number;
  /** `Titel N` or the file name. */
  name: string;
  reason: string;
}

/** Payload of the `export-progress` event. */
export interface ExportProgressData {
  /** 0-based position in the batch. */
  index: number;
  count: number;
  titleNumber: number;
  percent: number;
  etaSecs: number | null;
  speed: number | null;
  done: boolean;
}

/** Result of `export_titles`. */
export interface ExportResult {
  files: string[];
  warnings: string[];
}

/** Mirrors `plattenbau_core::drives::DriveInfo`. */
export interface DriveInfo {
  letter: string;
  path: string;
  label: string | null;
  hasMedia: boolean;
}

export type MediaKind = "series" | "movie";
export type ImageKind =
  "poster" | "fanart" | "seasonPoster" | "still" | "logo" | "banner" | "clearArt";

export interface ImageRef {
  url: string;
  previewUrl: string;
  kind: ImageKind;
  lang: string | null;
  source: string;
}

export interface ExternalIds {
  tmdb: string | null;
  imdb: string | null;
  tvdb: string | null;
  tvmaze: string | null;
}

export interface SearchHit {
  id: string;
  provider: string;
  kind: MediaKind;
  title: string;
  originalTitle: string;
  year: number | null;
  overview: string;
  poster: ImageRef | null;
}

export interface SeasonSummary {
  number: number;
  name: string;
  episodeCount: number;
  poster: ImageRef | null;
}

export interface Series {
  ids: ExternalIds;
  title: string;
  originalTitle: string;
  year: number | null;
  firstAirDate: string | null;
  overview: string;
  genres: string[];
  studio: string | null;
  poster: ImageRef | null;
  fanart: ImageRef | null;
  extraImages: ImageRef[];
  seasons: SeasonSummary[];
}

export interface Episode {
  season: number;
  number: number;
  title: string;
  overview: string;
  airDate: string | null;
  runtimeMins: number | null;
  still: ImageRef | null;
  source: string;
}

export interface Season {
  number: number;
  name: string;
  overview: string;
  poster: ImageRef | null;
  episodes: Episode[];
}

export interface Movie {
  ids: ExternalIds;
  title: string;
  originalTitle: string;
  year: number | null;
  releaseDate: string | null;
  overview: string;
  runtimeMins: number | null;
  genres: string[];
  studio: string | null;
  poster: ImageRef | null;
  fanart: ImageRef | null;
  extraImages: ImageRef[];
}

export interface DiscGuess {
  query: string;
  season: number | null;
  disc: number | null;
  year: number | null;
}

export interface Outcome<T> {
  warnings: string[];
  data: T;
}

/** What the user picked in the search dialog (kept per source in the session). */
export interface MediaSelection {
  kind: MediaKind;
  provider: string;
  id: string;
  title: string;
  year: number | null;
  /** Series only. */
  season: number | null;
  disc: number | null;
  series: Series | null;
  movie: Movie | null;
}

/** Mirrors `plattenbau_core::settings::Settings`. */
export interface Settings {
  tmdbApiKey: string;
  fanartApiKey: string;
  metadataLanguage: string;
  fallbackLanguage: string;
  targetDir: string;
  ffmpegDir: string;
  naming: NamingConfig;
  tracks: TrackRules;
  workDir: string;
  parallelEncodes: number;
  flagRules: { minSecs: number; duplicateToleranceSecs: number; playAllTolerance: number };
  defaultProfile: OutputProfile | null;
  notify: boolean;
  autoEject: boolean;
}

export interface NamingConfig {
  seriesTemplate: string;
  movieTemplate: string;
  seriesDir: string;
  moviesDir: string;
}

export interface TrackRules {
  audioLangs: string[];
  subtitleLangs: string[];
  dropCommentary: boolean;
}

export type ExtraKind = "featurette" | "behindTheScenes" | "trailer" | "other";

/** Mirrors `plattenbau_core::matching::Assignment`. */
export type Assignment =
  | { kind: "episodes"; season: number; numbers: number[] }
  /** Episode(s) with a title typed by the user. */
  | { kind: "namedEpisodes"; season: number; numbers: number[]; title: string }
  | { kind: "extra"; extra: ExtraKind; name: string }
  | { kind: "movie" }
  | { kind: "ignore" }
  /** The title could not be read – greyed out, never exported. */
  | { kind: "unreadable"; reason: string };

export interface PlanItem {
  titleNumber: number;
  part: number | null;
  range: [number, number] | null;
  durationSecs: number;
  assignment: Assignment;
  confidence: number;
  deviationSecs: number | null;
}

export interface MatchPlan {
  items: PlanItem[];
}

/** Mirrors `plattenbau_core::naming::MediaRef`. */
export type MediaRef =
  | { kind: "series"; title: string; year: number | null }
  | { kind: "movie"; title: string; year: number | null };

export type Collision = "skip" | "overwrite" | "rename";

export interface TargetInfo {
  path: string | null;
  exists: boolean;
}

export type Codec = "h265" | "h264";
export type ContainerKind = "mkv" | "mp4";
export type Quality = "high" | "medium" | "small";
export type HwEncoder = "nvenc" | "qsv" | "amf";
export type EncoderChoice = "auto" | "cpu" | HwEncoder;

/** Mirrors `plattenbau_core::encode::OutputProfile`; `null` elsewhere = lossless remux. */
export interface OutputProfile {
  codec: Codec;
  container: ContainerKind;
  quality: Quality;
  encoder: EncoderChoice;
  deinterlace: "auto" | "on" | "off";
  burnForced: boolean;
}

export type JobStatus =
  "waiting" | "reading" | "staged" | "encoding" | "done" | "failed" | "cancelled";

/** Mirrors `plattenbau_core::queue::JobItem`. */
export interface JobItem {
  title: Title;
  range: [number, number] | null;
  output: string;
  episode: { season: number; episodes: number[] } | null;
}

/** Mirrors `plattenbau_core::queue::Job`. */
export interface Job {
  id: number;
  label: string;
  fromDrive: boolean;
  items: JobItem[];
  profile: OutputProfile | null;
  metadata: unknown;
  status: JobStatus;
  readNext: number;
  encodeNext: number;
  staged: (string | null)[];
  itemPercent: number;
  etaSecs: number | null;
  error: string | null;
  warnings: string[];
  log: string[];
}

export interface Queue {
  jobs: Job[];
  paused: boolean;
}

export type VerifyIssue = { kind: "missing"; path: string } | { kind: "changed"; path: string };
