export type { AddDownloadRequest } from "./generated/AddDownloadRequest";
export type { AudioFormat } from "./generated/AudioFormat";
export type { DownloadKind } from "./generated/DownloadKind";
export type { ExtractionErrorKind } from "./generated/ExtractionErrorKind";
export type { FormatKind } from "./generated/FormatKind";
export type { MediaExtractionResult } from "./generated/MediaExtractionResult";
export type { MediaFormat } from "./generated/MediaFormat";
export type { MediaInfo } from "./generated/MediaInfo";
export type { MediaSelection } from "./generated/MediaSelection";
export type { AutomationSettings } from "./generated/AutomationSettings";
export type { AutomationStatus } from "./generated/AutomationStatus";
export type { BandwidthSchedule } from "./generated/BandwidthSchedule";
export type { Category } from "./generated/Category";
export type { DiskWarning } from "./generated/DiskWarning";
export type { DownloadRule } from "./generated/DownloadRule";
export type { DuplicateInfo } from "./generated/DuplicateInfo";
export type { DuplicateReason } from "./generated/DuplicateReason";
export type { HoldReason } from "./generated/HoldReason";
export type { RetryPlan } from "./generated/RetryPlan";
export type { RuleActions } from "./generated/RuleActions";
export type { RuleConditions } from "./generated/RuleConditions";
export type { RulePriority } from "./generated/RulePriority";
export type { CategoryCounts } from "./generated/CategoryCounts";
export type { FailedEntry } from "./generated/FailedEntry";
export type { LibraryItem } from "./generated/LibraryItem";
export type { LibraryPage } from "./generated/LibraryPage";
export type { LibraryQuery } from "./generated/LibraryQuery";
export type { LibrarySettings } from "./generated/LibrarySettings";
export type { LibrarySort } from "./generated/LibrarySort";
export type { ProcessingStatus } from "./generated/ProcessingStatus";
export type { PlaylistDefaults } from "./generated/PlaylistDefaults";
export type { PlaylistDownloadRequest } from "./generated/PlaylistDownloadRequest";
export type { PlaylistDownloadResult } from "./generated/PlaylistDownloadResult";
export type { PlaylistEntry } from "./generated/PlaylistEntry";
export type { PlaylistItemView } from "./generated/PlaylistItemView";
export type { PlaylistSummary } from "./generated/PlaylistSummary";
export type { PlaylistView } from "./generated/PlaylistView";
export type { QualityProfile } from "./generated/QualityProfile";
export type { SlowMode } from "./generated/SlowMode";
export type { SkipReason } from "./generated/SkipReason";
export type { PlaylistInfo } from "./generated/PlaylistInfo";
export type { SubtitleTrack } from "./generated/SubtitleTrack";
export type { AppInfo } from "./generated/AppInfo";
export type { Checksum } from "./generated/Checksum";
export type { ChecksumAlgorithm } from "./generated/ChecksumAlgorithm";
export type { DownloadError } from "./generated/DownloadError";
export type { DownloadId } from "./generated/DownloadId";
export type { DownloadOrigin } from "./generated/DownloadOrigin";
export type { DownloadState } from "./generated/DownloadState";
export type { DownloadTask } from "./generated/DownloadTask";
export type { EngineHealth } from "./generated/EngineHealth";
export type { EngineSettings } from "./generated/EngineSettings";
export type { GlobalStats } from "./generated/GlobalStats";
export type { HttpHeader } from "./generated/HttpHeader";
export type { IpcError } from "./generated/IpcError";
export type { IpcErrorCode } from "./generated/IpcErrorCode";
export type { ProgressEvent } from "./generated/ProgressEvent";
export type { ProgressUpdate } from "./generated/ProgressUpdate";
export type { QueuePosition } from "./generated/QueuePosition";
export type { TaskStatus } from "./generated/TaskStatus";

export { TASK_STATUSES, isTaskStatus } from "./domain/task-status";
export { isIpcError } from "./domain/ipc-error";
export { EVENTS } from "./domain/events";

export {
  addDownloadPayloadSchema,
  subfolderName,
  bridgeTaskSchema,
  hostEventSchemas,
  hostMessageSchema,
  requestSchema,
  type AddDownloadPayload,
  type BridgeTask,
  type HostMessage,
  type NativeRequest,
  type NativeRequestType,
} from "./protocol/messages";
