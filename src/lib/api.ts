import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

import type {
  ExternalIds,
  Collision,
  DiscGuess,
  KindGuess,
  DriveInfo,
  MediaKind,
  Movie,
  SearchHit,
  Season,
  Series,
  Settings,
  TargetInfo,
  VerifyIssue,
  ExportProgressData,
  IsoProgressData,
  Episode,
  ExportResult,
  MatchPlan,
  MediaRef,
  HwEncoder,
  OutputProfile,
  Queue,
  FfmpegStatusData,
  SourceAnalysis,
  Title,
  UnreadableTitle,
  BlurayStatus,
  BdPlusMaterial,
} from "./types";

/** Thin wrappers around Tauri commands (src-tauri/src/lib.rs). */
export function ffmpegStatus(): Promise<FfmpegStatusData> {
  return invoke<FfmpegStatusData>("ffmpeg_status");
}

/** `name` overrides the detected source name (e.g. the disc label of a drive). */
export function analyzeSource(path: string, name?: string): Promise<SourceAnalysis> {
  return invoke<SourceAnalysis>("analyze_source", { path, name: name ?? null });
}

export function cancelAnalyze(): Promise<void> {
  return invoke("cancel_analyze");
}

export function onAnalyzeProgress(
  cb: (p: { done: number; total: number }) => void,
): Promise<UnlistenFn> {
  return listen<{ done: number; total: number }>("analyze-progress", (e) => cb(e.payload));
}

export function exportTitles(request: {
  titles: Title[];
  targetDir: string;
  sourceName: string;
}): Promise<ExportResult> {
  return invoke<ExportResult>("export_titles", { request });
}

export function cancelExport(): Promise<void> {
  return invoke("cancel_export");
}

export function onExportProgress(cb: (p: ExportProgressData) => void): Promise<UnlistenFn> {
  return listen<ExportProgressData>("export-progress", (e) => cb(e.payload));
}

/** Writes a decrypted Blu-ray folder as an ISO image; returns the German result text. */
export function exportIso(source: string, target: string): Promise<string> {
  return invoke<string>("export_iso", { source, target });
}

export function cancelIso(): Promise<void> {
  return invoke("cancel_iso");
}

export function onIsoProgress(cb: (p: IsoProgressData) => void): Promise<UnlistenFn> {
  return listen<IsoProgressData>("iso-progress", (e) => cb(e.payload));
}

export function listDrives(): Promise<DriveInfo[]> {
  return invoke<DriveInfo[]>("list_drives");
}

export function blurayStatus(): Promise<BlurayStatus> {
  return invoke<BlurayStatus>("bluray_status");
}

export function blurayKeydbUpdate(): Promise<string> {
  return invoke<string>("bluray_keydb_update");
}

export function blurayBdplusState(): Promise<BdPlusMaterial> {
  return invoke<BdPlusMaterial>("bluray_bdplus_state");
}

/** Fetch the BD+ conversion table for one disc from the community database. */
export function blurayBdplusFetch(discId: string): Promise<string> {
  return invoke<string>("bluray_bdplus_fetch", { discId });
}

/** Support report; `anonymize` shortens user paths. */
export function blurayDiagnostics(anonymize: boolean): Promise<string> {
  return invoke<string>("bluray_diagnostics", { anonymize });
}

/** Remember the right playlist for this disc (Screen-Pass override). */
export function bluraySetPlaylist(discId: string, playlist: number): Promise<void> {
  return invoke("bluray_set_playlist", { discId, playlist });
}

export function ejectDrive(letter: string): Promise<void> {
  return invoke("eject_drive", { letter });
}

export function onDrivesChanged(cb: (drives: DriveInfo[]) => void): Promise<UnlistenFn> {
  return listen<DriveInfo[]>("drives-changed", (e) => cb(e.payload));
}

export function getSettings(): Promise<Settings> {
  return invoke<Settings>("get_settings");
}

export function saveSettings(settings: Settings): Promise<void> {
  return invoke("save_settings", { settings });
}

export function guessDisc(label: string): Promise<DiscGuess> {
  return invoke<DiscGuess>("guess_disc", { label });
}

/** Movie or series from the title lengths and the label (Task_35). */
export function guessMediaKind(label: string, titles: Title[]): Promise<KindGuess> {
  return invoke<KindGuess>("guess_media_kind", { label, titles });
}

export function searchMedia(
  query: string,
  kind: MediaKind | null,
): Promise<{ hits: SearchHit[]; warnings: string[] }> {
  return invoke("search_media", { query, kind });
}

export function seriesDetails(
  provider: string,
  id: string,
): Promise<{ series: Series; warnings: string[]; titleFallback?: boolean }> {
  return invoke("series_details", { provider, id });
}

export function seasonDetails(
  series: Series,
  number: number,
): Promise<{ season: Season; warnings: string[]; fallbackTitles?: number[] }> {
  return invoke("season_details", { series, number });
}

export function movieDetails(id: string): Promise<{ movie: Movie; warnings: string[] }> {
  return invoke("movie_details", { id });
}

/** Existing archive folder of this series/movie (same ID or name), if any. */
export function findMediaFolder(
  targetDir: string,
  media: MediaRef,
  ids: ExternalIds,
): Promise<string | null> {
  return invoke<string | null>("find_media_folder", { targetDir, media, ids });
}

export function proposePlan(request: {
  titles: Title[];
  episodes: Episode[];
  season: number;
  disc: number;
  startEpisode: number | null;
  movie: boolean;
  targetDir: string | null;
  media: MediaRef | null;
  /** Series/movie folder ("" or missing = default name). */
  mediaDir?: string | null;
  /** Unreadable titles: shown in the plan and keep their episode slot. */
  unreadable?: UnreadableTitle[];
}): Promise<{ plan: MatchPlan; startEpisode: number }> {
  return invoke("propose_plan", { request });
}

export function exportPlan(request: {
  plan: MatchPlan;
  titles: Title[];
  targetDir: string;
  media: MediaRef;
  mediaDir?: string | null;
  episodes: Episode[];
  collision: Collision;
  series: Series | null;
  season: Season | null;
  movie: Movie | null;
  profile: OutputProfile | null;
}): Promise<ExportResult> {
  return invoke<ExportResult>("export_plan", { request });
}

export function previewTargets(request: {
  plan: MatchPlan;
  targetDir: string;
  media: MediaRef;
  mediaDir?: string | null;
  episodes: Episode[];
  profile: OutputProfile | null;
}): Promise<TargetInfo[]> {
  return invoke<TargetInfo[]>("preview_targets", { request });
}

export function applyTrackRules(titles: Title[]): Promise<Title[]> {
  return invoke<Title[]>("apply_track_rules", { titles });
}

export function encoderInfo(): Promise<{ hardware: HwEncoder[] }> {
  return invoke("encoder_info");
}

export function estimateSize(request: {
  titles: Title[];
  plan: MatchPlan;
  profile: OutputProfile | null;
}): Promise<number> {
  return invoke<number>("estimate_size", { request });
}

export function queueGet(): Promise<Queue> {
  return invoke<Queue>("queue_get");
}

export function queueAdd(request: {
  label: string;
  fromDrive: boolean;
  plan: MatchPlan;
  titles: Title[];
  targetDir: string;
  media: MediaRef;
  mediaDir?: string | null;
  episodes: Episode[];
  collision: Collision;
  series: Series | null;
  season: Season | null;
  movie: Movie | null;
  profile: OutputProfile | null;
  /** Full-disc MakeMKV backup instead of title exports (Task_48). */
  backup?: boolean;
}): Promise<number> {
  return invoke<number>("queue_add", { request });
}

export const queuePause = (paused: boolean): Promise<void> => invoke("queue_pause", { paused });
export const queueCancel = (id: number): Promise<void> => invoke("queue_cancel", { id });
export const queueRemove = (id: number): Promise<boolean> => invoke("queue_remove", { id });
/** "Aufräumen": removes finished jobs (list entries only); returns how many. */
export const queueRemoveFinished = (): Promise<number> => invoke("queue_remove_finished");
export const queueMove = (id: number, delta: number): Promise<void> =>
  invoke("queue_move", { id, delta });
export const queueRetry = (id: number): Promise<boolean> => invoke("queue_retry", { id });
export const queueRetryRescue = (id: number): Promise<boolean> =>
  invoke("queue_retry_rescue", { id });
export const queueRetryRescueSectors = (id: number): Promise<boolean> =>
  invoke("queue_retry_rescue_sectors", { id });

export function onQueueChanged(cb: (q: Queue) => void): Promise<UnlistenFn> {
  return listen<Queue>("queue-changed", (e) => cb(e.payload));
}

export function verifyArchive(root: string): Promise<VerifyIssue[]> {
  return invoke<VerifyIssue[]>("verify_archive", { root });
}

export function testApiKeys(
  tmdbKey: string,
  fanartKey: string,
): Promise<{ tmdb: string | null; fanart: string | null }> {
  return invoke("test_api_keys", { tmdbKey, fanartKey });
}

export const queueReport = (): Promise<string> => invoke<string>("queue_report");

export const saveReport = (targetDir: string): Promise<string> =>
  invoke<string>("save_report", { targetDir });

/** Write the disc structure as an anonymised regression fixture; returns the path. */
export const exportDiscFixture = (
  analysis: SourceAnalysis,
  episodes: Episode[],
  plan: MatchPlan | null,
  disc: number,
  path: string,
): Promise<string> =>
  invoke<string>("export_disc_fixture", { analysis, episodes, plan, disc, path });
