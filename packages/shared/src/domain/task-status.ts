import type { TaskStatus } from "../generated/TaskStatus";

/**
 * Every task status, in lifecycle order. `satisfies` rejects unknown values
 * and the assertion below rejects missing ones, so the list can't drift from
 * the Rust enum.
 */
export const TASK_STATUSES = [
  "queued",
  "extracting",
  "downloading",
  "processing",
  "completed",
  "paused",
  "failed",
  "cancelled",
] as const satisfies readonly TaskStatus[];

type AssertNever<T extends never> = T;
/** Compile-time only: errors if a `TaskStatus` variant is missing above. */
export type TaskStatusListIsExhaustive = AssertNever<
  Exclude<TaskStatus, (typeof TASK_STATUSES)[number]>
>;

export function isTaskStatus(value: unknown): value is TaskStatus {
  return typeof value === "string" && (TASK_STATUSES as readonly string[]).includes(value);
}
