<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref } from "vue";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { state } from "@/store/library";
import Icon from "./Icon.vue";

const maximized = ref(false);
let appWindow: ReturnType<typeof getCurrentWindow> | null = null;
let unbindResize: (() => void) | null = null;

function currentWindow() {
  if (!appWindow) appWindow = getCurrentWindow();
  return appWindow;
}

function syncMaximized(value: boolean) {
  maximized.value = value;
  document.documentElement.dataset.maximized = value ? "true" : "false";
}

async function refreshMaximized() {
  try {
    syncMaximized(await currentWindow().isMaximized());
  } catch {
    syncMaximized(false);
  }
}

onMounted(async () => {
  await refreshMaximized();
  try {
    unbindResize = await currentWindow().onResized(() => {
      void refreshMaximized();
    });
  } catch {
    unbindResize = null;
  }
});

onBeforeUnmount(() => {
  unbindResize?.();
});

async function minimize() {
  await currentWindow().minimize();
}

async function toggleMaximize() {
  await currentWindow().toggleMaximize();
  await refreshMaximized();
}

async function close() {
  await currentWindow().close();
}
</script>

<template>
  <header class="titlebar">
    <div class="brand" data-tauri-drag-region>
      <span class="brand-mark" aria-hidden="true">
        <svg viewBox="0 0 24 24" width="17" height="17">
          <rect x="3" y="13" width="3.6" height="7" rx="1.6" fill="currentColor" />
          <rect x="8.7" y="9.5" width="3.6" height="10.5" rx="1.6" fill="currentColor" opacity="0.82" />
          <rect x="14.4" y="5.5" width="3.6" height="14.5" rx="1.6" fill="currentColor" opacity="0.64" />
          <circle cx="20.5" cy="5.4" r="2.1" fill="currentColor" />
        </svg>
      </span>
      <span class="brand-name">LaunchDeck</span>
      <span class="brand-version">0.1.0</span>
    </div>

    <div class="titlebar-spacer" data-tauri-drag-region />

    <div class="titlebar-actions">
      <button
        class="title-action"
        type="button"
        title="设置"
        @click="state.settingsVisible = true"
      >
        <Icon name="gear" :size="15" />
      </button>
    </div>

    <div class="window-controls">
      <button class="control" type="button" aria-label="最小化" title="最小化" @click="minimize">
        <Icon name="minimize" :size="15" :stroke-width="2" />
      </button>
      <button
        class="control"
        type="button"
        :aria-label="maximized ? '还原' : '最大化'"
        :title="maximized ? '还原' : '最大化'"
        @click="toggleMaximize"
      >
        <Icon :name="maximized ? 'restore' : 'maximize'" :size="14" :stroke-width="2" />
      </button>
      <button class="control close" type="button" aria-label="关闭" title="关闭" @click="close">
        <Icon name="close" :size="15" :stroke-width="2" />
      </button>
    </div>
  </header>
</template>

<style scoped>
.titlebar {
  display: flex;
  align-items: center;
  height: 44px;
  padding: 0 0 0 16px;
  border-bottom: 1px solid var(--border);
  background: var(--titlebar-bg, transparent);
  user-select: none;
}

.brand {
  display: flex;
  align-items: center;
  gap: 8px;
  height: 100%;
  cursor: default;
}

.brand-mark {
  display: grid;
  place-items: center;
  width: 24px;
  height: 24px;
  border-radius: 6px;
  background: var(--accent-soft);
  color: var(--accent);
}

.brand-name {
  color: var(--text);
  font-size: 14px;
  font-weight: 600;
  letter-spacing: 0.01em;
}

.brand-version {
  padding: 1px 6px;
  border: 1px solid var(--border);
  border-radius: 5px;
  color: var(--text-dim);
  font-size: 12px;
  font-variant-numeric: tabular-nums;
}

.titlebar-spacer {
  flex: 1;
  height: 100%;
}

.titlebar-actions {
  display: flex;
  align-items: center;
  margin-right: 4px;
}

.title-action {
  display: grid;
  place-items: center;
  width: 30px;
  height: 26px;
  padding: 0;
  border: 0;
  border-radius: 6px;
  background: transparent;
  color: var(--text-muted);
  cursor: pointer;
  transition: background 130ms ease, color 130ms ease;
}

.title-action:hover {
  background: var(--surface-hover);
  color: var(--text);
}

.window-controls {
  display: flex;
  height: 100%;
}

.control {
  display: grid;
  place-items: center;
  width: 44px;
  height: 100%;
  padding: 0;
  border: 0;
  border-radius: 0;
  background: transparent;
  color: var(--text-muted);
  cursor: pointer;
  transition: background 120ms ease, color 120ms ease;
}

.control:hover {
  background: color-mix(in srgb, var(--text) 9%, transparent);
  color: var(--text);
}

.control.close:hover {
  background: #e81123;
  color: #ffffff;
}
</style>