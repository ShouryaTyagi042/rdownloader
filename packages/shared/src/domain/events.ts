/** Event names emitted by the backend. Mirrors `rdownloader_core::ipc::events`. */
export const EVENTS = {
  task: "downloads://task",
  progress: "downloads://progress",
  engine: "engine://health",
  removed: "downloads://removed",
  capture: "capture://request",
  library: "library://changed",
  automation: "automation://status",
} as const;
