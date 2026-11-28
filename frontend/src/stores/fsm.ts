import { Accessor, createSignal, onCleanup, untrack } from "solid-js";
import { EntityStatus, logTransition } from "../types/fsm";

export interface EntityFsm<T> {
  status: Accessor<EntityStatus>;
  error: Accessor<string | null>;
  data: Accessor<T>;
  transitionTo: (
    next: EntityStatus,
    reason: string,
    updater?: T | ((prev: T) => T),
    errorMsg?: string | null
  ) => void;
  setData: (updater: T | ((prev: T) => T)) => void;
  setIntervalTracked: (fn: () => void, ms: number) => number;
  clearTimers: () => void;
}

export function createEntityFsm<T>(entityId: string, initialData: T, initialStatus: EntityStatus = "idle"): EntityFsm<T> {
  const [status, setStatus] = createSignal<EntityStatus>(initialStatus);
  const [error, setError] = createSignal<string | null>(null);
  const [data, setData] = createSignal<T>(initialData);
  const activeTimers = new Set<number>();

  const clearTimers = () => {
    for (const id of activeTimers) {
      window.clearInterval(id);
    }
    activeTimers.clear();
  };

  onCleanup(clearTimers);

  const transitionTo = (
    next: EntityStatus,
    reason: string,
    updater?: T | ((prev: T) => T),
    errorMsg?: string | null
  ) => {
    const old = untrack(status);
    if (next === "idle" || next === "disconnected" || next === "error") {
      clearTimers();
    }
    if (updater !== undefined) {
      setData(() => (typeof updater === "function" ? (updater as (prev: T) => T)(untrack(data)) : updater));
    }
    if (next === "error") {
      setError(errorMsg ?? reason);
    } else if (errorMsg !== undefined) {
      setError(errorMsg);
    } else if (next === "idle" || next === "active") {
      setError(null);
    }
    if (old !== next) {
      logTransition(entityId, old, next, reason);
      setStatus(next);
    }
  };

  const setIntervalTracked = (fn: () => void, ms: number) => {
    const id = window.setInterval(fn, ms);
    activeTimers.add(id);
    return id;
  };

  return {
    status,
    error,
    data,
    transitionTo,
    setData: (u) => setData(() => (typeof u === "function" ? (u as (prev: T) => T)(untrack(data)) : u)),
    setIntervalTracked,
    clearTimers,
  };
}
