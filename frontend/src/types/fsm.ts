export type EntityStatus =
  | "disconnected"
  | "idle"
  | "loading"
  | "active"
  | "paused"
  | "error";

export function resolveEntityStatus(dto: { status?: string; running?: boolean; error?: string | null }): EntityStatus {
  if (dto.status) {
    const s = dto.status.toLowerCase();
    if (s === "disconnected" || s === "idle" || s === "loading" || s === "active" || s === "paused" || s === "error") {
      return s;
    }
    if (s === "running" || s === "in_progress" || s === "started") return "active";
    if (s === "failed") return "error";
    if (s === "completed" || s === "success" || s === "cancelled") return "idle";
  }
  if (dto.error) return "error";
  if (dto.running) return "active";
  return "idle";
}

export function logTransition(entityId: string, oldStatus: EntityStatus, newStatus: EntityStatus, reason: string) {
  if (oldStatus !== newStatus) {
    console.info(`[FSM] Entity ${entityId}: ${oldStatus} -> ${newStatus} (Reason: ${reason})`);
  }
}
