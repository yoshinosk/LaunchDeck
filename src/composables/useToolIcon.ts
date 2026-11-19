import { api } from "@/api";

type Listener = (url: string | null) => void;

const cache = new Map<string, string>();
const queue: Array<{ key: string; id: number; size: number }> = [];
const pending = new Set<string>();
const activeKeys = new Set<string>();
const listeners = new Map<string, Set<Listener>>();
let active = 0;
const MAX_ACTIVE = 4;

function pump() {
  while (active < MAX_ACTIVE && queue.length > 0) {
    const job = queue.shift();
    if (!job) return;
    active += 1;
    activeKeys.add(job.key);

    api
      .getItemIcon(job.id, job.size)
      .then((url) => {
        if (url) cache.set(job.key, url);
        listeners.get(job.key)?.forEach((listener) => listener(url));
        listeners.delete(job.key);
      })
      .catch(() => {
        listeners.get(job.key)?.forEach((listener) => listener(null));
        listeners.delete(job.key);
      })
      .finally(() => {
        activeKeys.delete(job.key);
        pending.delete(job.key);
        active -= 1;
        pump();
      });
  }
}

export function requestItemIcon(
  id: number,
  modifiedAt: number,
  icon: string | null,
  listener: Listener,
): () => void {
  const key = `${id}:${modifiedAt}:${icon ?? ""}`;
  const cached = cache.get(key);
  if (cached) {
    listener(cached);
    return () => {};
  }

  let group = listeners.get(key);
  if (!group) {
    group = new Set<Listener>();
    listeners.set(key, group);
  }
  group.add(listener);

  if (!pending.has(key)) {
    pending.add(key);
    queue.push({ key, id, size: 128 });
    pump();
  }

  return () => {
    const current = listeners.get(key);
    current?.delete(listener);
    if (current && current.size === 0) {
      listeners.delete(key);
      // 卡片已经滚出视口，尚未开始的图标请求可以直接取消。
      if (!activeKeys.has(key)) {
        const index = queue.findIndex((job) => job.key === key);
        if (index >= 0) {
          queue.splice(index, 1);
          pending.delete(key);
        }
      }
    }
  };
}
