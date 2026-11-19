<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import type { Item } from "@/api/types";
import { api } from "@/api";
import { applyTheme } from "@/theme";
import { DEFAULT_SETTINGS, isTauri, state } from "@/store/library";
import Icon from "./Icon.vue";
import ToolIcon from "./ToolIcon.vue";

type EmptyMode = "recent" | "most";

const query = ref("");
const items = ref<Item[]>([]);
const selected = ref(0);
const loading = ref(false);
const emptyMode = ref<EmptyMode>("recent");
const historyQueries = ref<string[]>([]);
const notice = ref("");
const input = ref<HTMLInputElement | null>(null);
let timer: number | undefined;
let noticeTimer: number | undefined;
let unbindFocus: (() => void) | null = null;
let unbindShown: (() => void) | null = null;
// 本次显示后是否真正拿到过焦点。焦点移交过程中可能出现短暂的 LostFocus，
// 没拿到过焦点就隐藏会把刚弹出来的面板误关掉，也会让面板永远停在无焦点状态。
let focusedSinceShow = false;
// 失焦后不立刻关闭，先等一小会儿再复查：show 之后焦点会在顶层窗口和
// WebView2 子窗口之间交接一次，这一下会冒出一个假的 Focused(false)。
let hideTimer: number | undefined;
// 聚焦调度：onMounted、quick-search-shown、窗口 Focused(true) 都会请求聚焦，
// 以前各自起一条重试链，全选于是被重复执行。现在共用一条链，全选按「每次显示」记一次。
let focusTimer: number | undefined;
let focusRetries = 0;
let selectPending = false;

const title = computed(() => {
  if (query.value.trim()) return "搜索结果";
  return emptyMode.value === "recent" ? "最近使用" : "最常用";
});
const shortcutLabel = computed(
  () => state.settings.quickSearchShortcut || "Ctrl+Alt+Space",
);
const subtitle = computed(() => {
  if (query.value.trim()) return `${items.value.length} 个匹配项目`;
  return emptyMode.value === "recent"
    ? "按最近启动时间排序"
    : "按启动次数排序";
});

async function load() {
  loading.value = true;
  try {
    const keyword = query.value.trim();
    if (keyword) {
      const result = await api.listItems({ query: keyword, sort: "smart" });
      items.value = result.slice(0, 10);
    } else if (emptyMode.value === "recent") {
      let result = await api.listItems({ recentOnly: true, sort: "recent" });
      if (result.length === 0) {
        result = await api.listItems({ sort: "most" });
      }
      items.value = result.slice(0, 10);
    } else {
      let result = await api.listItems({ sort: "most" });
      const launched = result.filter((item) => item.openCount > 0);
      if (launched.length > 0) result = launched;
      items.value = result.slice(0, 10);
    }
    selected.value = 0;
  } catch {
    items.value = [];
  } finally {
    loading.value = false;
  }
}

function setEmptyMode(mode: EmptyMode) {
  if (emptyMode.value === mode) return;
  emptyMode.value = mode;
  void load();
  focusInput(false);
}

async function refreshHistory() {
  try {
    historyQueries.value = await api.listRecentSearches(6);
  } catch {
    historyQueries.value = [];
  }
}

function applyHistory(value: string) {
  query.value = value;
  focusInput(false);
}

async function clearHistory() {
  try {
    await api.clearSearchHistory();
  } catch {
    // 忽略：下次刷新会重新拉取
  }
  historyQueries.value = [];
  focusInput(false);
}

async function openMainPanel() {
  try {
    await close();
    await api.openMainWindow();
  } catch (error) {
    showNotice(String(error), 2600);
  }
}

function showNotice(message: string, duration = 2000) {
  notice.value = message;
  window.clearTimeout(noticeTimer);
  noticeTimer = window.setTimeout(() => {
    notice.value = "";
  }, duration);
}

function focusInput(select = false, retries = 2) {
  if (select) selectPending = true;
  focusRetries = Math.max(focusRetries, retries);
  window.clearTimeout(focusTimer);
  focusTimer = window.setTimeout(applyFocus, 0);
}

/**
 * 真正执行聚焦。全选只在 selectPending 为真时做一次：
 * 面板显示后会被多次补聚焦（show 事件、窗口焦点、后端定时 refocus 都会触发），
 * 每次都 select() 会把用户刚输入的内容/正在进行的输入法组词再次全选打断。
 */
function applyFocus() {
  focusTimer = undefined;
  const el = input.value;
  if (!el) {
    scheduleFocusRetry();
    return;
  }
  el.focus();
  if (selectPending) {
    selectPending = false;
    if (el.value) el.select();
  }
  // 窗口刚显示时 Windows 可能还没把键盘焦点交给 WebView，稍后补几次弱聚焦。
  scheduleFocusRetry();
}

function scheduleFocusRetry() {
  if (focusRetries <= 0) return;
  focusRetries -= 1;
  window.clearTimeout(focusTimer);
  focusTimer = window.setTimeout(applyFocus, 90);
}

function onWindowFocus() {
  window.clearTimeout(hideTimer);
  hideTimer = undefined;
  focusedSinceShow = true;
  focusInput(false);
}

/**
 * 失焦关闭必须二次确认。
 * Windows 上把键盘焦点交给 WebView2 子窗口时，顶层窗口会收到一次 WM_KILLFOCUS，
 * Tauri 于是上报 Focused(false)，但此时页面其实仍然拿着键盘（document.hasFocus() 为真）。
 * 之前收到事件就 hide()，表现出来就是「快捷键唤出后面板一闪就没了」。
 */
function scheduleHide(delay = 140) {
  window.clearTimeout(hideTimer);
  hideTimer = window.setTimeout(() => {
    hideTimer = undefined;
    // 从没真正拿到过焦点（前台切换失败）时不关，避免面板刚出现就消失。
    if (!focusedSinceShow) return;
    // 页面仍有键盘焦点说明只是窗口内部交接，不关。
    if (document.hasFocus()) return;
    void close();
  }, delay);
}

function onVisibilityChange() {
  if (document.visibilityState === "visible") focusInput(false);
}

/** 窗口级失焦：延迟复查后再决定是否关闭。 */
function onWindowBlur() {
  scheduleHide();
}

/** 点击面板空白处也把焦点交回搜索框，避免后续按键没地方落。 */
function onShellClick(event: MouseEvent) {
  const target = event.target as HTMLElement | null;
  if (target?.closest("button, a, input")) return;
  focusInput(false);
}

async function close() {
  if (!isTauri) return;
  const { getCurrentWindow } = await import("@tauri-apps/api/window");
  await getCurrentWindow().hide();
}

async function recordQuery() {
  const keyword = query.value.trim();
  if (!keyword) return;
  try {
    await api.recordSearch(keyword);
    await refreshHistory();
  } catch {
    // 历史记录失败不影响启动
  }
}

/**
 * 启动成功后立刻重置搜索状态：面板被 hide 后不一定再走一次 Focused(true)，
 * 只依赖“重新显示时清空”会在某些时序下残留上一次的关键词。
 */
function resetSearchState() {
  window.clearTimeout(timer);
  timer = undefined;
  query.value = "";
  selected.value = 0;
  notice.value = "";
  window.clearTimeout(noticeTimer);
}

async function launch(item: Item, asAdmin = false) {
  try {
    await api.launchItem(item.id, asAdmin);
    await recordQuery();
    resetSearchState();
    await close();
  } catch (error) {
    showNotice(String(error), 2600);
  }
}

async function reveal(item: Item) {
  try {
    await api.revealItem(item.id);
    await recordQuery();
    await close();
  } catch (error) {
    showNotice(String(error), 2600);
  }
}

async function copyPath(item: Item) {
  try {
    await navigator.clipboard.writeText(item.target);
  } catch {
    const area = document.createElement("textarea");
    area.value = item.target;
    document.body.appendChild(area);
    area.select();
    document.execCommand("copy");
    area.remove();
  }
  showNotice(`已复制：${item.target}`);
}

function move(delta: number) {
  if (items.value.length === 0) return;
  selected.value =
    (selected.value + delta + items.value.length) % items.value.length;
}

function isTextField(target: EventTarget | null): boolean {
  const el = target as HTMLElement | null;
  if (!el) return false;
  return el.tagName === "INPUT" || el.tagName === "TEXTAREA" || el.isContentEditable;
}

/** 焦点不在搜索框时，把按下的字符补进搜索框并聚焦，避免第一次按键丢失。 */
function typeIntoSearch(char: string) {
  const el = input.value;
  if (!el) return;
  const focused = document.activeElement === el;
  const start = focused ? (el.selectionStart ?? el.value.length) : el.value.length;
  const end = focused ? (el.selectionEnd ?? el.value.length) : el.value.length;
  query.value = `${el.value.slice(0, start)}${char}${el.value.slice(end)}`;
  const caret = start + char.length;
  nextTick(() => {
    el.focus();
    el.setSelectionRange(caret, caret);
  });
}

function onKeydown(event: KeyboardEvent) {
  const isEscape =
    event.key === "Escape" || event.key === "Esc" || event.keyCode === 27;
  // 组字状态下 Esc 先交给输入法取消候选，避免打断中文输入。
  if (isEscape && !event.isComposing) {
    event.preventDefault();
    void close();
    return;
  }
  if (event.isComposing) return;
  if (event.key === "ArrowDown") {
    event.preventDefault();
    move(1);
    return;
  }
  if (event.key === "ArrowUp") {
    event.preventDefault();
    move(-1);
    return;
  }
  if (event.key === "Enter") {
    event.preventDefault();
    const item = items.value[selected.value];
    if (!item) return;
    if (event.ctrlKey && event.shiftKey) {
      void reveal(item);
    } else if (event.ctrlKey) {
      void launch(item, true);
    } else if (event.shiftKey) {
      void copyPath(item);
    } else {
      void launch(item);
    }
    return;
  }
  // 已经在输入框里：交给输入框自己处理。
  if (isTextField(event.target)) return;
  if (event.ctrlKey || event.altKey || event.metaKey) return;
  if (event.key.length === 1) {
    event.preventDefault();
    typeIntoSearch(event.key);
    return;
  }
  // 中文输入法起手会先发 Process/229，先把焦点交回搜索框，后续按键才能正常组词。
  if (event.key === "Process" || event.keyCode === 229) {
    input.value?.focus();
  }
}

watch(query, () => {
  window.clearTimeout(timer);
  timer = window.setTimeout(load, 180);
});

onMounted(async () => {
  // 用窗口级监听，焦点落在面板任意位置（甚至窗口本身）时 Esc 和直接输入都有效。
  window.addEventListener("keydown", onKeydown, true);
  window.addEventListener("focus", onWindowFocus);
  window.addEventListener("blur", onWindowBlur);
  document.addEventListener("visibilitychange", onVisibilityChange);
  applyTheme(DEFAULT_SETTINGS);
  try {
    const settings = await api.getSettings();
    state.settings = settings;
    applyTheme(settings);
  } catch {
    // 浏览器预览时忽略
  }
  await load();
  await refreshHistory();
  focusInput(true);

  if (isTauri) {
    try {
      const { getCurrentWindow } = await import("@tauri-apps/api/window");
      const quickWindow = getCurrentWindow();
      const unlisten = await quickWindow.onFocusChanged(({ payload }) => {
        if (payload) {
          window.clearTimeout(hideTimer);
          hideTimer = undefined;
          // 只在本次显示后第一次拿到焦点时清空重置，
          // 避免补聚焦引起的重新聚焦把用户正在输入的内容清掉。
          if (!focusedSinceShow) {
            focusedSinceShow = true;
            query.value = "";
            notice.value = "";
            load();
            refreshHistory();
          }
          // 焦点事件只补聚焦，不请求全选：全选由 quick-search-shown 统一申请一次，
          // 后端定时 refocus 与 Focused(true) 都会走到这里，重复 select 会打断用户输入。
          focusInput(false);
        } else {
          // 延迟复查，过滤窗口内部焦点交接产生的假失焦。
          scheduleHide();
        }
      });
      unbindFocus = unlisten;
    } catch {
      unbindFocus = null;
    }
    try {
      // 后端 show 之后会主动发一次事件，确保面板一出现搜索框就已经吃到键盘。
      const { listen } = await import("@tauri-apps/api/event");
      unbindShown = await listen("quick-search-shown", () => {
        window.clearTimeout(hideTimer);
        hideTimer = undefined;
        // 复用已经持有键盘焦点的事实，避免第一次 Focused(true) 还没到就允许失焦关闭。
        focusedSinceShow = document.hasFocus();
        // 第一次显示时 WebView2 拿到键盘要更久，多补几次弱聚焦；
        // 全选只申请一次，后续补聚焦由 selectPending 保证不会再触发。
        focusInput(true, 4);
      });
    } catch {
      unbindShown = null;
    }
  }
});

onBeforeUnmount(() => {
  window.removeEventListener("keydown", onKeydown, true);
  window.removeEventListener("focus", onWindowFocus);
  window.removeEventListener("blur", onWindowBlur);
  document.removeEventListener("visibilitychange", onVisibilityChange);
  window.clearTimeout(timer);
  window.clearTimeout(noticeTimer);
  window.clearTimeout(hideTimer);
  window.clearTimeout(focusTimer);
  unbindFocus?.();
  unbindShown?.();
});
</script>

<template>
  <div class="quick-shell" @click="onShellClick">
    <header class="quick-head" data-tauri-drag-region>
      <span class="quick-mark">✦</span>
      <span class="quick-title">快速搜索</span>
      <span class="quick-hint">Esc 关闭 · ↑↓ 选择</span>
    </header>

    <div class="quick-search">
      <Icon name="search" :size="18" />
      <input
        ref="input"
        v-model="query"
        type="text"
        placeholder="搜索名称、拼音、路径、备注或别名…"
        spellcheck="false"
      />
      <span v-if="loading" class="spinner" />
      <button
        class="quick-open-main"
        type="button"
        title="打开 LaunchDeck 主界面"
        aria-label="打开主界面"
        @mousedown.prevent
        @click="openMainPanel"
      >
        <Icon name="grid" :size="14" />
      </button>
    </div>

    <div v-if="!query.trim()" class="quick-tools">
      <div class="quick-mode" role="tablist">
        <button
          type="button"
          :class="{ on: emptyMode === 'recent' }"
          @mousedown.prevent
          @click="setEmptyMode('recent')"
        >
          最近使用
        </button>
        <button
          type="button"
          :class="{ on: emptyMode === 'most' }"
          @mousedown.prevent
          @click="setEmptyMode('most')"
        >
          最常用
        </button>
      </div>
      <div v-if="historyQueries.length > 0" class="quick-history">
        <span class="quick-history-label">最近搜索</span>
        <button
          v-for="value in historyQueries"
          :key="value"
          type="button"
          class="quick-chip"
          :title="value"
          @mousedown.prevent
          @click="applyHistory(value)"
        >
          {{ value }}
        </button>
        <button
          type="button"
          class="quick-chip clear"
          @mousedown.prevent
          @click="clearHistory"
        >
          清除
        </button>
      </div>
    </div>

    <div class="quick-result-head">
      <span>{{ title }}</span>
      <span>{{ subtitle }}</span>
    </div>

    <div class="quick-results">
      <button
        v-for="(item, index) in items"
        :key="item.id"
        type="button"
        class="quick-row"
        :class="{ selected: index === selected }"
        @mouseenter="selected = index"
        @mousedown.prevent
        @click="launch(item)"
      >
        <ToolIcon :item="item" :size="38" />
        <span class="quick-row-copy">
          <span class="quick-row-name">{{ item.name }}</span>
          <span class="quick-row-path" :title="item.target">{{ item.target }}</span>
          <span v-if="item.remark" class="quick-row-note" :title="item.remark">{{ item.remark }}</span>
        </span>
        <span class="quick-row-meta">
          <span v-if="item.categoryName" class="quick-tag">{{ item.categoryName }}</span>
          <span class="quick-enter">↵</span>
        </span>
      </button>

      <div v-if="items.length === 0 && !loading" class="quick-empty">
        <span class="empty-glyph">⌕</span>
        <p>没有找到匹配的项目</p>
        <small>试试更短的关键词，或先在主界面添加项目。</small>
      </div>
    </div>

    <footer class="quick-foot">
      <span v-if="notice" class="quick-notice" :title="notice">{{ notice }}</span>
      <span v-else class="quick-actions">
        <b>↵</b> 启动
        <b>Ctrl+↵</b> 管理员
        <b>Shift+↵</b> 复制路径
        <b>Ctrl+Shift+↵</b> 定位
      </span>
      <span class="quick-shortcut">{{ shortcutLabel }} 呼出</span>
    </footer>
  </div>
</template>

<style scoped>
.quick-shell {
  display: flex;
  flex-direction: column;
  height: 100vh;
  padding: 0 16px 10px;
  border: 1px solid var(--border-strong);
  border-radius: 18px;
  background:
    radial-gradient(700px 300px at 50% -30%, var(--accent-soft), transparent 70%),
    color-mix(in srgb, var(--bg) 96%, transparent);
  box-shadow: 0 30px 80px rgba(0, 0, 0, 0.5);
  overflow: hidden;
}

.quick-head {
  display: flex;
  align-items: center;
  gap: 8px;
  height: 42px;
  color: var(--text-dim);
  font-size: 10px;
}

.quick-mark {
  display: grid;
  place-items: center;
  width: 22px;
  height: 22px;
  border-radius: 7px;
  background: var(--accent-soft);
  color: var(--accent);
  font-size: 12px;
}

.quick-title {
  color: var(--text-muted);
  font-size: 11px;
}

.quick-hint {
  margin-left: auto;
  font-size: 9.5px;
}

.quick-search {
  display: flex;
  align-items: center;
  gap: 9px;
  height: 46px;
  padding: 0 13px;
  border: 1px solid var(--accent-line);
  border-radius: 12px;
  background: var(--surface);
  color: var(--accent);
  box-shadow: 0 0 0 3px var(--accent-soft);
}

.quick-search input {
  flex: 1;
  min-width: 0;
  border: 0;
  outline: none;
  background: transparent;
  color: var(--text);
  font: inherit;
  font-size: 14px;
}

.quick-search input::placeholder {
  color: var(--text-dim);
}

.spinner {
  width: 13px;
  height: 13px;
  border: 2px solid var(--accent-soft);
  border-top-color: var(--accent);
  border-radius: 50%;
  animation: spin 800ms linear infinite;
}

.quick-tools {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 9px 2px 0;
}

.quick-mode {
  display: flex;
  flex: none;
  padding: 2px;
  border: 1px solid var(--border);
  border-radius: 8px;
  background: var(--surface);
}

.quick-mode button {
  padding: 4px 8px;
  border: 0;
  border-radius: 6px;
  background: transparent;
  color: var(--text-dim);
  font-size: 9.5px;
  cursor: pointer;
}

.quick-mode button.on {
  background: var(--accent-soft);
  color: var(--accent);
}

.quick-history {
  display: flex;
  flex: 1;
  min-width: 0;
  align-items: center;
  gap: 5px;
  overflow: hidden;
}

.quick-history-label {
  flex: none;
  color: var(--text-dim);
  font-size: 9px;
}

.quick-chip {
  max-width: 120px;
  overflow: hidden;
  padding: 3px 7px;
  border: 1px solid var(--border);
  border-radius: 7px;
  background: transparent;
  color: var(--text-muted);
  font-size: 9px;
  text-overflow: ellipsis;
  white-space: nowrap;
  cursor: pointer;
}

.quick-chip:hover {
  border-color: var(--accent-line);
  color: var(--text);
}

.quick-chip.clear {
  flex: none;
  color: var(--text-dim);
}

.quick-result-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 12px 4px 7px;
  color: var(--text-dim);
  font-size: 10px;
}

.quick-results {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
}

.quick-row {
  display: flex;
  align-items: center;
  gap: 9px;
  width: 100%;
  min-height: 56px;
  padding: 6px 8px;
  border: 1px solid transparent;
  border-radius: 11px;
  background: transparent;
  color: var(--text-muted);
  text-align: left;
  cursor: pointer;
  transition: background 120ms ease, border-color 120ms ease;
}

.quick-row.selected {
  border-color: var(--accent-line);
  background: var(--accent-soft);
  color: var(--text);
}

.quick-row-copy {
  display: flex;
  flex: 1;
  min-width: 0;
  flex-direction: column;
  gap: 2px;
}

.quick-row-name {
  overflow: hidden;
  color: var(--text);
  font-size: 12.5px;
  font-weight: 600;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.quick-row-path {
  overflow: hidden;
  color: var(--text-dim);
  font-family: "Cascadia Mono", "Consolas", ui-monospace, monospace;
  font-size: 9.5px;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.quick-row-note {
  overflow: hidden;
  color: var(--text-dim);
  font-size: 9.5px;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.quick-row-meta {
  display: flex;
  align-items: center;
  gap: 7px;
}

.quick-tag {
  max-width: 100px;
  overflow: hidden;
  padding: 2px 6px;
  border-radius: 5px;
  background: rgba(255, 255, 255, 0.06);
  color: var(--text-muted);
  font-size: 9px;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.quick-enter {
  display: grid;
  place-items: center;
  width: 20px;
  height: 20px;
  border: 1px solid var(--border);
  border-radius: 5px;
  color: var(--text-dim);
  font-size: 9px;
  opacity: 0;
}

.quick-row.selected .quick-enter {
  opacity: 1;
}

.quick-empty {
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  height: 100%;
  min-height: 120px;
  color: var(--text-dim);
  text-align: center;
}

.empty-glyph {
  display: grid;
  place-items: center;
  width: 44px;
  height: 44px;
  border: 1px solid var(--border);
  border-radius: 14px;
  color: var(--text-dim);
  font-size: 22px;
}

.quick-empty p {
  margin: 10px 0 2px;
  color: var(--text-muted);
  font-size: 12px;
}

.quick-empty small {
  font-size: 10px;
}

.quick-foot {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  height: 28px;
  border-top: 1px solid var(--border);
  color: var(--text-dim);
  font-size: 9px;
}

.quick-foot span {
  display: flex;
  align-items: center;
  gap: 4px;
}

.quick-actions {
  min-width: 0;
  overflow: hidden;
  white-space: nowrap;
}

.quick-actions b {
  padding: 1px 4px;
  border: 1px solid var(--border);
  border-radius: 4px;
  color: var(--text-muted);
  font-weight: 500;
}

.quick-notice {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  color: var(--accent);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.quick-shortcut {
  flex: none;
}

.quick-open-main {
  display: grid;
  flex: none;
  place-items: center;
  width: 22px;
  height: 22px;
  padding: 0;
  border: 0;
  border-radius: 6px;
  background: transparent;
  color: var(--text-dim);
  cursor: pointer;
  transition: color 120ms ease, background 120ms ease;
}

.quick-open-main:hover {
  color: var(--accent);
  background: var(--accent-soft);
}

.dot {
  width: 4px;
  height: 4px;
  border-radius: 50%;
  background: var(--accent);
}
</style>
