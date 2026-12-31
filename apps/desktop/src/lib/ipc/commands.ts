import {
  isIpcError,
  type AddDownloadRequest,
  type AppInfo,
  type DownloadId,
  type DownloadTask,
  type EngineHealth,
  type EngineSettings,
  type ExtractionErrorKind,
  type IpcError,
  type IpcErrorCode,
  type AutomationSettings,
  type AutomationStatus,
  type BandwidthSchedule,
  type Category,
  type DownloadRule,
  type DuplicateInfo,
  type LibraryItem,
  type LibraryPage,
  type LibraryQuery,
  type LibrarySettings,
  type MediaExtractionResult,
  type PlaylistDefaults,
  type PlaylistDownloadRequest,
  type PlaylistDownloadResult,
  type PlaylistSummary,
  type PlaylistView,
  type QueuePosition,
  type SlowMode,
} from "@rdownloader/shared";
import { invoke } from "@tauri-apps/api/core";

/**
 * Typed wrappers around Tauri commands. Components and stores call these,
 * never `invoke` directly, so every command name and payload shape lives in
 * one place.
 */

/** Rejection type of every command wrapper: a real `Error` carrying the backend code. */
export class CommandError extends Error implements IpcError {
  readonly code: IpcErrorCode;
  readonly reason?: ExtractionErrorKind;
  readonly duplicate?: DuplicateInfo;

  constructor(error: IpcError) {
    super(error.message);
    this.name = "CommandError";
    this.code = error.code;
    if (error.reason) this.reason = error.reason;
    if (error.duplicate) this.duplicate = error.duplicate;
  }
}

/** Normalises anything a command can reject with into the backend error shape. */
export function toIpcError(error: unknown): IpcError {
  if (isIpcError(error)) {
    const { reason, duplicate } = error as { reason?: unknown; duplicate?: unknown };
    const out: IpcError = { code: error.code, message: error.message };
    if (typeof reason === "string") out.reason = reason as ExtractionErrorKind;
    if (typeof duplicate === "object" && duplicate !== null)
      out.duplicate = duplicate as DuplicateInfo;
    return out;
  }
  const message = error instanceof Error ? error.message : String(error);
  return { code: "INTERNAL", message };
}

async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(command, args);
  } catch (error) {
    throw new CommandError(toIpcError(error));
  }
}

export function getAppInfo(): Promise<AppInfo> {
  return call<AppInfo>("app_info");
}

export function listDownloads(): Promise<DownloadTask[]> {
  return call<DownloadTask[]>("list_downloads");
}

export function addDownload(request: AddDownloadRequest): Promise<DownloadTask> {
  return call<DownloadTask>("add_download", { request });
}

export function pauseDownload(id: DownloadId): Promise<DownloadTask> {
  return call<DownloadTask>("pause_download", { id });
}

export function resumeDownload(id: DownloadId): Promise<DownloadTask> {
  return call<DownloadTask>("resume_download", { id });
}

export function cancelDownload(id: DownloadId): Promise<DownloadTask> {
  return call<DownloadTask>("cancel_download", { id });
}

export function retryDownload(id: DownloadId): Promise<DownloadTask> {
  return call<DownloadTask>("retry_download", { id });
}

export function getEngineHealth(): Promise<EngineHealth> {
  return call<EngineHealth>("engine_health");
}

export function getEngineSettings(): Promise<EngineSettings> {
  return call<EngineSettings>("get_engine_settings");
}

export function updateEngineSettings(settings: EngineSettings): Promise<EngineSettings> {
  return call<EngineSettings>("update_engine_settings", { settings });
}

export function getSlowMode(): Promise<SlowMode> {
  return call<SlowMode>("get_slow_mode");
}

/** Saves slow mode; running downloads change speed at once. */
export function setSlowMode(slowMode: SlowMode): Promise<SlowMode> {
  return call<SlowMode>("set_slow_mode", { slowMode });
}

/** Opens the web page a download came from in the default browser. */
export function openSourcePage(id: DownloadId): Promise<void> {
  return call<undefined>("open_source_page", { id });
}

export function removeDownload(id: DownloadId): Promise<void> {
  return call<undefined>("remove_download", { id });
}

/** Pauses every queued or transferring download; resolves to how many changed. */
export function pauseAll(): Promise<number> {
  return call<number>("pause_all");
}

/** Resumes every paused download; resolves to how many changed. */
export function resumeAll(): Promise<number> {
  return call<number>("resume_all");
}

export function moveDownload(id: DownloadId, position: QueuePosition): Promise<DownloadTask> {
  return call<DownloadTask>("move_download", { id, position });
}

/** Opens a completed download with its default app (the backend resolves the path). */
export function openDownload(id: DownloadId): Promise<void> {
  return call<undefined>("open_download", { id });
}

/** Shows a completed download in Finder. */
export function revealDownload(id: DownloadId): Promise<void> {
  return call<undefined>("reveal_download", { id });
}

/** Reads formats, subtitles and playlist entries for a media page (yt-dlp). */
export function extractMedia(url: string): Promise<MediaExtractionResult> {
  return call<MediaExtractionResult>("extract_media", { url });
}

export function getMediaHealth(): Promise<EngineHealth> {
  return call<EngineHealth>("media_health");
}

export function importPlaylist(url: string, refresh = false): Promise<PlaylistView> {
  return call<PlaylistView>("import_playlist", { url, refresh });
}

export function listPlaylists(): Promise<PlaylistSummary[]> {
  return call<PlaylistSummary[]>("list_playlists");
}

export function getPlaylist(id: string): Promise<PlaylistView> {
  return call<PlaylistView>("get_playlist", { id });
}

export function downloadPlaylist(
  request: PlaylistDownloadRequest,
): Promise<PlaylistDownloadResult> {
  return call<PlaylistDownloadResult>("download_playlist", { request });
}

export function getPlaylistDefaults(): Promise<PlaylistDefaults> {
  return call<PlaylistDefaults>("get_playlist_defaults");
}

export function updatePlaylistDefaults(defaults: PlaylistDefaults): Promise<PlaylistDefaults> {
  return call<PlaylistDefaults>("update_playlist_defaults", { defaults });
}

export function listLibrary(query: LibraryQuery): Promise<LibraryPage> {
  return call<LibraryPage>("list_library", { query });
}

export function getLibraryItem(id: DownloadId): Promise<LibraryItem> {
  return call<LibraryItem>("get_library_item", { id });
}

/** `null` returns the item to its automatic category. */
export function setLibraryCategory(
  id: DownloadId,
  category: Category | null,
): Promise<LibraryItem> {
  return call<LibraryItem>("set_library_category", { id, category });
}

/** Re-processes failed and missing items; resolves to how many. */
export function rescanLibrary(): Promise<number> {
  return call<number>("rescan_library");
}

export function getLibrarySettings(): Promise<LibrarySettings> {
  return call<LibrarySettings>("get_library_settings");
}

export function updateLibrarySettings(settings: LibrarySettings): Promise<LibrarySettings> {
  return call<LibrarySettings>("update_library_settings", { settings });
}

export function getAutomationSettings(): Promise<AutomationSettings> {
  return call<AutomationSettings>("get_automation_settings");
}

export function updateAutomationSettings(
  settings: AutomationSettings,
): Promise<AutomationSettings> {
  return call<AutomationSettings>("update_automation_settings", { settings });
}

export function getAutomationStatus(): Promise<AutomationStatus> {
  return call<AutomationStatus>("automation_status");
}

export function listRules(): Promise<DownloadRule[]> {
  return call<DownloadRule[]>("list_rules");
}

/** Creates the rule when `id` is empty, otherwise updates it. */
export function saveRule(rule: DownloadRule): Promise<DownloadRule> {
  return call<DownloadRule>("save_rule", { rule });
}

export function deleteRule(id: string): Promise<void> {
  return call<undefined>("delete_rule", { id });
}

export function reorderRules(ids: string[]): Promise<DownloadRule[]> {
  return call<DownloadRule[]>("reorder_rules", { ids });
}

export function listSchedules(): Promise<BandwidthSchedule[]> {
  return call<BandwidthSchedule[]>("list_schedules");
}

/** Creates the schedule when `id` is empty, otherwise updates it. */
export function saveSchedule(schedule: BandwidthSchedule): Promise<BandwidthSchedule> {
  return call<BandwidthSchedule>("save_schedule", { schedule });
}

export function deleteSchedule(id: string): Promise<void> {
  return call<undefined>("delete_schedule", { id });
}
