import { createSignal } from "solid-js";

export interface ToastItem {
  id: number;
  kind: "success" | "error" | "info";
  message: string;
}

const [toasts, setToasts] = createSignal<ToastItem[]>([]);
let nextId = 1;

export function pushToast(kind: ToastItem["kind"], message: string) {
  const id = nextId++;
  setToasts((prev) => [...prev, { id, kind, message }]);
  window.setTimeout(() => {
    setToasts((prev) => prev.filter((t) => t.id !== id));
  }, 3500);
}

export const toast = {
  success: (msg: string) => pushToast("success", msg),
  error: (msg: string) => pushToast("error", msg),
  info: (msg: string) => pushToast("info", msg),
};

export { toasts };
