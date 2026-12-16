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
  | { kind: "dvdTitle"; path: string; title: number }
  | { kind: "blurayTitle"; path: string; playlist: number }
  // Field names stay snake_case: serde renames the variants only.
  | { kind: "makeMkvTitle"; exe: string; disc_index: number; title_id: number }
  | { kind: "bluraySegments"; files: string[] }
  | { kind: "file"; path: string }
  /** DVD title rescued into a VOB; ids map analysis stream index → MPEG stream id. */
  | { kind: "rescuedVob"; path: string; ids: [number, number][] };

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

export type TitleFlag =
  | { kind: "short" }
  | { kind: "duplicate"; of: number }
  | { kind: "playAll" }
  | { kind: "variant"; of: number }
  | { kind: "part"; of: number };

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
  /** Playlist facts (Blu-ray only). */
  bluray?: BlurayTitleInfo | null;
  /** Key missing: no stream can be read yet. */
  needsKey?: boolean;
  /** BD+ without VM/tables: picture errors possible. */
  bdplusRisk?: boolean;
  /** Obfuscation role of this playlist. */
  obfuscation?: "confirmed" | "suspected" | "alternative" | null;
  /** DVD structural protection: gaps possible. */
  structuralRisk?: boolean;
  /** Unreadable during the analysis: copied sector by sector in the queue (reason). */
  rescue?: string | null;
  /** The disc structure decided the flags (no length guessing in the UI). */
  structureKnown?: boolean;
  /** MakeMKV facts (optional backend). */
  makemkv?: MakemkvTitleInfo | null;
  /** Read via raw segments from a background decrypter. */
  transparent?: boolean;
}

/** Mirrors `plattenbau_core::source::MakemkvTitleInfo`. */
export interface MakemkvTitleInfo {
  name: string | null;
  sizeBytes: number;
  source: string | null;
}

/** Mirrors `plattenbau_core::source::BlurayTitleInfo`. */
export interface BlurayTitleInfo {
  playlist: number;
  angles: number;
  playitems: number;
  clips: string[];
  obfuscated: boolean;
  segments?: BluraySegment[];
}

export interface BluraySegment {
  clip: string;
  inTicks: number;
  outTicks: number;
}

export type BlurayLevel = "none" | "metadataOnly" | "aacs" | "aacsBdPlus" | "full" | "uhd";
/** Mirrors `plattenbau_core::bluray::bdplus::BdPlusCode`. */
export interface BdPlusCode {
  date: number;
  year: number;
  month: number;
  day: number;
  generation: number;
  newerThanTable: boolean;
}

export type BdPlusState = "none" | "neededButUnavailable" | "vmReady" | "tablesReady";
export type BdPlusVmState = "missing" | "partial" | "ready";
export type BdPlusTableState = "missing" | { ready: number };

export interface KeydbSummary {
  path: string | null;
  exists: boolean;
  entries: number;
  withVuk: number;
  withUnitKeys: number;
  ageDays: number | null;
}

export interface DiscStatus {
  discId: string | null;
  needsKey: boolean;
  reason: string | null;
  discInf: boolean;
}

/** Mirrors `plattenbau_core::bluray::decrypter::Decrypter`. */
export interface Decrypter {
  kind: "anyDvd" | "passkey" | "xreveal" | "dvdfab";
  process: string;
}

/** Mirrors `plattenbau_core::bluray::BlurayStatus`. */
export interface BlurayStatus {
  level: BlurayLevel;
  libbluray: boolean;
  aacsDll: string | null;
  bdplusDll: string | null;
  keydb: KeydbSummary;
  bdplusVm: boolean;
  bdplusTables: number;
  bdplusVmState: BdPlusVmState;
  bdplusTableState: BdPlusTableState;
  hints: string[];
  lastDisc: DiscStatus | null;
  makemkv: string | null;
  makemkvVersion: string | null;
  makemkvLicense: "registered" | "trial" | "expired" | "unknown";
  decrypters: Decrypter[];
}

/** Mirrors `plattenbau_core::bluray::bdplus::BdPlusMaterial`. */
export interface BdPlusMaterial {
  vm: BdPlusVmState;
  tables: BdPlusTableState;
}

export type ObfuscationSource = "override" | "discInf" | "bdjHint" | "heuristic";

/** Mirrors `plattenbau_core::bluray::obfuscation::ObfuscationReport`. */
export interface ObfuscationReport {
  groupSize: number;
  source: ObfuscationSource;
  playlist: number;
  warning: string | null;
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
  kind: "dvd" | "iso" | "bluray" | "bdav" | "avchd" | "files";
  name: string;
  path: string;
  titles: Title[];
  warnings: string[];
  /** Titles/files that could not be read (shown greyed out with the reason). */
  unreadable?: UnreadableTitle[];
  /** Empty filler titles ("looks empty"): no content, no episode slot. */
  empty?: UnreadableTitle[];
  discId?: string | null;
  needsKey?: boolean;
  bdplus?: BdPlusState | null;
  /** BD+ generation and date from the SVM header (Task_45). */
  bdplusCode?: BdPlusCode | null;
  /** 3D Blu-ray (MVC); only the base view is archived (Task_47). */
  threeD?: boolean;
  obfuscation?: ObfuscationReport | null;
  mkbVersion?: number | null;
  /** DVD structural protection detected (ARccOS/PuppetLock/RipGuard). */
  structuralProtection?: boolean;
  /** UHD facts (only for UHD Blu-rays, experimental). */
  uhd?: UhdInfo | null;
}

export type LibreDriveState =
  "enabled" | "possibleNotEnabled" | "possiblePatchedFirmware" | "unavailable" | "unknown";

/** Mirrors `plattenbau_core::bluray::uhd::UhdInfo`. */
export interface UhdInfo {
  /** MKB version (`0x52` → 82), not an AACS handbook version. */
  mkbVersion: number | null;
  busEncryptionRisk: boolean;
  unitKeysKnown: boolean;
  /** Bus-Encryption flag of Content000.cer; null without certificate. */
  busEncryptionEnabled?: boolean | null;
  readDataKeyCached?: boolean;
  busEncryptionCapable?: boolean | null;
  libredrive: LibreDriveState;
  hdr: "hdr10" | "hdr10Plus" | "dolbyVision" | "hlg" | null;
}

/** Mirrors `plattenbau_core::drive_profile::DriveProfile`. */
export interface DriveProfile {
  vendor: string;
  product: string;
  revision: string;
  firmwareDate: string | null;
  serial: string | null;
  aacsVersion: number | null;
  aacsActive: boolean | null;
  busEncryptionSupport: boolean | null;
  readDriveCert: boolean | null;
  agidCount: number | null;
  currentProfile: number | null;
}

export interface DllInfo {
  path: string;
  size: number;
  sha256: string;
}

export interface KeydbInfo {
  path: string | null;
  exists: boolean;
  entries: number;
  withVuk: number;
  withUnitKeys: number;
  ageDays: number | null;
}

export interface BdPlusInfo {
  dir: string | null;
  dll: string | null;
  material: BdPlusMaterial;
}

export interface DiscInfo {
  path: string;
  mkbVersion: number | null;
  aacs: boolean;
  bdplus: boolean;
  hasDiscInf: boolean;
  discId: string | null;
  bdplusGeneration: number | null;
  bdplusDate: string | null;
  threeD: boolean;
}

/** Mirrors `plattenbau_core::bluray::diagnostics::Diagnostics`. */
export interface Diagnostics {
  app: string;
  os: string;
  ffmpeg: string;
  ffmpegVersion: string | null;
  dlls: DllInfo[];
  keydb: KeydbInfo;
  bdplus: BdPlusInfo;
  drive: string | null;
  driveProfile: DriveProfile | null;
  libredrive: LibreDriveState | null;
  disc: DiscInfo | null;
  structural: boolean;
  makemkv: string | null;
  makemkvVersion: string | null;
  makemkvLicense: "registered" | "trial" | "expired" | "unknown" | null;
  notes: string[];
  appdata?: string | null;
  userProfile?: string | null;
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

/** Payload of the `iso-progress` event. */
export interface IsoProgressData {
  written: number;
  total: number;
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

export interface KindGuess {
  /** null: cannot tell. */
  kind: MediaKind | null;
  confidence: number;
  reason: string;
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
  /** Series title not in the preferred language (English TVmaze title). */
  titleFallback?: boolean;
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
  /** Explicit KEYDB path (empty = default locations). */
  blurayKeydbPath: string;
  blurayKeydbUrl: string;
  blurayAutoUpdate: boolean;
  /** Allow BD+ discs without VM/tables (possible picture errors). */
  blurayAllowBdplusRisk: boolean;
  /** One-time "own discs, legal copies" hint acknowledged. */
  blurayLegalAck: boolean;
  blurayBackend: BlurayBackend;
  /** Per-episode files next to the videos; missing = both on. */
  sidecars?: SidecarOptions;
}

/** Mirrors `plattenbau_core::nfo::SidecarOptions`. */
export interface SidecarOptions {
  episodeNfo: boolean;
  episodeThumbs: boolean;
}

export type BlurayBackend = "auto" | "libbluray" | "makemkv";

export interface NamingConfig {
  seriesTemplate: string;
  movieTemplate: string;
  seriesDir: string;
  moviesDir: string;
  /** Year in the series/movie folder name; missing = true. */
  folderYear?: boolean;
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
  /** Last failure was a read error: the rescue mode can help. */
  rescuable?: boolean;
  /** Reads past unreadable spots instead of failing. */
  rescue?: boolean;
  /** Copies the title sector by sector first (only unreadable sectors are lost). */
  rescueSectors?: boolean;
  /** Ended in an earlier round: left out of "Gesamt" (`Job::earlier_round`). */
  earlierRound?: boolean;
  /** Items read again once because their work file was of no use (`Job::restaged`). */
  restaged?: number[];
  /** Volume label of the disc a drive job was queued from (`Job::disc_label`). */
  discLabel?: string | null;
  /** Full-disc MakeMKV backup instead of title encoding (Task_48). */
  backup?: boolean;
}

export interface Queue {
  jobs: Job[];
  paused: boolean;
}

export type VerifyIssue = { kind: "missing"; path: string } | { kind: "changed"; path: string };
