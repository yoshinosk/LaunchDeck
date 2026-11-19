<script setup lang="ts">
import { onMounted, ref } from "vue";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { state } from "@/store/library";
import Icon from "./Icon.vue";

const maximized = ref(false);
let appWindow: ReturnType<typeof getCurrentWindow> | null = null;

function currentWindow() {
  if (!appWindow) appWindow = getCurrentWindow();
  return appWindow;
}

onMounted(async () => {
  try {
    maximized.value = await currentWindow().isMaximized();
  } catch {
    maximized.value = false;
  }
});

async function minimize() {
  await currentWindow().minimize();
}

async function toggleMaximize() {
  await currentWindow().toggleMaximize();
  maximized.value = await currentWindow().isMaximized();
}

async function close() {
  await currentWindow().close();
}
</script>

<template>
  <header class="titlebar">
    <div class="brand" data-tauri-drag-region>
      <span class="brand-mark" aria-hidden="true">
        <svg viewBox="0 0 24 24" width="18" height="18">
          <rect x="3" y="13" width="3.6" height="7" rx="1.6" fill="#5eead4" />
          <rect x="8.7" y="9.5" width="3.6" height="10.5" rx="1.6" fill="#46dfd0" />
          <rect x="14.4" y="5.5" width="3.6" height="14.5" rx="1.6" fill="#22d3ee" />
          <circle cx="20.5" cy="5.4" r="2.1" fill="#fbbf24" />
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
      <button class="control" type="button" aria-label="最小化" @click="minimize">
        <Icon name="minimize" :size="15" :stroke-width="2" />
      </button>
      <button class="control" type="button" aria-label="最大化" @click="toggleMaximize">
        <Icon :name="maximized ? 'restore' : 'maximize'" :size="14" :stroke-width="2" />
      </button>
      <button class="control close" type="button" aria-label="关闭" @click="close">
        <Icon name="close" :size="15" :stroke-width="2" />
      </button>
    </div>
  </header>
</template>

<style scoped>
.titlebar {
  display: flex;
  align-items: center;
  height: 48px;
  padding: 0 10px 0 18px;
  border-bottom: 1px solid var(--border);
  background: var(--titlebar-bg, rgba(9, 12, 17, 0.72));
  backdrop-filter: blur(18px);
  user-select: none;
}

.brand {
  display: flex;
  align-items: center;
  gap: 9px;
  height: 100%;
  cursor: default;
}

.brand-mark {
  display: grid;
  place-items: center;
  width: 26px;
  height: 26px;
  border-radius: 9px;
  background: rgba(94, 234, 212, 0.08);
  border: 1px solid rgba(94, 234, 212, 0.16);
}

.brand-name {
  font-size: 12.5px;
  font-weight: 650;
  letter-spacing: 0.01em;
}

.brand-version {
  padding: 2px 6px;
  border-radius: 999px;
  border: 1px solid var(--border);
  color: var(--text-dim);
  font-size: 10px;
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
  width: 32px;
  height: 30px;
  padding: 0;
  border: 0;
  border-radius: 8px;
  background: transparent;
  color: var(--text-muted);
  cursor: pointer;
}

.title-action:hover {
  background: var(--surface-hover);
  color: var(--text);
}

.window-controls {
  display: flex;
  gap: 2px;
}

.control {
  display: grid;
  place-items: center;
  width: 38px;
  height: 30px;
  padding: 0;
  border: 0;
  border-radius: 8px;
  background: transparent;
  color: var(--text-muted);
  cursor: pointer;
  transition: background 160ms ease, color 160ms ease;
}

.control:hover {
  background: rgba(255, 255, 255, 0.07);
  color: var(--text);
}

.control.close:hover {
  background: rgba(248, 113, 113, 0.18);
  color: #fecaca;
}
</style>
