/**
 * Vitest manual mock for the IPC command layer, activated per test file with
 * `vi.mock("@/lib/ipc/commands")`. Error helpers stay real; every command is
 * a `vi.fn()` configured by `installBackend()` in `src/test/backend.ts`.
 */
import { vi } from "vitest";

import type * as Actual from "../commands";

const actual = await vi.importActual<typeof Actual>("../commands");

export const CommandError = actual.CommandError;
export const toIpcError = actual.toIpcError;

export const getAppInfo = vi.fn<typeof Actual.getAppInfo>();
export const listDownloads = vi.fn<typeof Actual.listDownloads>();
export const addDownload = vi.fn<typeof Actual.addDownload>();
export const pauseDownload = vi.fn<typeof Actual.pauseDownload>();
export const resumeDownload = vi.fn<typeof Actual.resumeDownload>();
export const cancelDownload = vi.fn<typeof Actual.cancelDownload>();
export const retryDownload = vi.fn<typeof Actual.retryDownload>();
export const getEngineHealth = vi.fn<typeof Actual.getEngineHealth>();
export const getEngineSettings = vi.fn<typeof Actual.getEngineSettings>();
export const updateEngineSettings = vi.fn<typeof Actual.updateEngineSettings>();
export const getSlowMode = vi.fn<typeof Actual.getSlowMode>();
export const setSlowMode = vi.fn<typeof Actual.setSlowMode>();
export const openSourcePage = vi.fn<typeof Actual.openSourcePage>();
export const removeDownload = vi.fn<typeof Actual.removeDownload>();
export const pauseAll = vi.fn<typeof Actual.pauseAll>();
export const resumeAll = vi.fn<typeof Actual.resumeAll>();
export const moveDownload = vi.fn<typeof Actual.moveDownload>();
export const openDownload = vi.fn<typeof Actual.openDownload>();
export const revealDownload = vi.fn<typeof Actual.revealDownload>();
export const extractMedia = vi.fn<typeof Actual.extractMedia>();
export const getMediaHealth = vi.fn<typeof Actual.getMediaHealth>();
export const importPlaylist = vi.fn<typeof Actual.importPlaylist>();
export const listPlaylists = vi.fn<typeof Actual.listPlaylists>();
export const getPlaylist = vi.fn<typeof Actual.getPlaylist>();
export const downloadPlaylist = vi.fn<typeof Actual.downloadPlaylist>();
export const getPlaylistDefaults = vi.fn<typeof Actual.getPlaylistDefaults>();
export const updatePlaylistDefaults = vi.fn<typeof Actual.updatePlaylistDefaults>();
export const listLibrary = vi.fn<typeof Actual.listLibrary>();
export const getLibraryItem = vi.fn<typeof Actual.getLibraryItem>();
export const setLibraryCategory = vi.fn<typeof Actual.setLibraryCategory>();
export const rescanLibrary = vi.fn<typeof Actual.rescanLibrary>();
export const getLibrarySettings = vi.fn<typeof Actual.getLibrarySettings>();
export const updateLibrarySettings = vi.fn<typeof Actual.updateLibrarySettings>();
export const getAutomationSettings = vi.fn<typeof Actual.getAutomationSettings>();
export const updateAutomationSettings = vi.fn<typeof Actual.updateAutomationSettings>();
export const getAutomationStatus = vi.fn<typeof Actual.getAutomationStatus>();
export const listRules = vi.fn<typeof Actual.listRules>();
export const saveRule = vi.fn<typeof Actual.saveRule>();
export const deleteRule = vi.fn<typeof Actual.deleteRule>();
export const reorderRules = vi.fn<typeof Actual.reorderRules>();
export const listSchedules = vi.fn<typeof Actual.listSchedules>();
export const saveSchedule = vi.fn<typeof Actual.saveSchedule>();
export const deleteSchedule = vi.fn<typeof Actual.deleteSchedule>();
