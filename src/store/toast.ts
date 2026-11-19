import { reactive } from "vue";

export type ToastKind = "success" | "error" | "info";

export interface ToastItem {
  id: number;
  text: string;
  kind: ToastKind;
}

export const toasts = reactive<ToastItem[]>([]);

let sequence = 0;

export function pushToast(text: string, kind: ToastKind = "success") {
  const id = ++sequence;
  toasts.push({ id, text, kind });
  window.setTimeout(() => {
    const index = toasts.findIndex((item) => item.id === id);
    if (index >= 0) toasts.splice(index, 1);
  }, 2400);
}
