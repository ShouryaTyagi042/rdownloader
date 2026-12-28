export type { AppInfo } from "./generated/AppInfo";
export type { IpcError } from "./generated/IpcError";
export type { IpcErrorCode } from "./generated/IpcErrorCode";
export type { TaskStatus } from "./generated/TaskStatus";

export { TASK_STATUSES, isTaskStatus } from "./domain/task-status";
export { isIpcError } from "./domain/ipc-error";
