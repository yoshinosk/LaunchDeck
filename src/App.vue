<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import {
  allVisibleSelected,
  currentCategory,
  currentData,
  currentSort,
  currentSubtitle,
  currentTitle,
  currentView,
  library,
  scanningCount,
  scanningFound,
  scanningLabel,
  selectedCount,
  state,
  totalSources,
  totalTools,
  visibleItems,
} from "@/store/library";
import BatchMoveDialog from "@/components/BatchMoveDialog.vue";
import AiClassifyDialog from "@/components/AiClassifyDialog.vue";
import AiRemarkDialog from "@/components/AiRemarkDialog.vue";
import CategoryDialog from "@/components/CategoryDialog.vue";
import CategoryMenu from "@/components/CategoryMenu.vue";
import CategorySettingsPanel from "@/components/CategorySettingsPanel.vue";
import ConfirmDialog from "@/components/ConfirmDialog.vue";
import ContextMenu from "@/components/ContextMenu.vue";
import EmptyState from "@/components/EmptyState.vue";
import Icon from "@/components/Icon.vue";
import ItemDialog from "@/components/ItemDialog.vue";
import SettingsDialog from "@/components/SettingsDialog.vue";
import Sidebar from "@/components/Sidebar.vue";
import TitleBar from "@/components/TitleBar.vue";
import Toast from "@/components/Toast.vue";
import ToolCard from "@/components/ToolCard.vue";
import ToolList from "@/components/ToolList.vue";
import VirtualCollection from "@/components/VirtualCollection.vue";

const searchInput = ref<HTMLInputElement | null>(null);
const contentRef = ref<HTMLElement | null>(null);
const settingsWrap = ref<HTMLElement | null>(null);
const showCategorySettings = ref(false);
const isTauri = "__TAURI_INTERNALS__" in window;
let unbindEvents: (() => void) | null = null;
let unbindDrop: (() => void) | null = null;
let onDocumentClick: ((event: MouseEvent) => void) | null = null;
let onKeydown: ((event: KeyboardEvent) => void) | null = null;

const kinds = [
  { id: "all", label: "全部" },
  { id: "exe", label: "EXE" },
  { id: "lnk", label: "快捷方式" },
  { id: "script", label: "脚本" },
  { id: "url", label: "网址" },
  { id: "folder", label: "文件夹" },
  { id: "appx", label: "应用" },
];

const sortOptions = [
  { id: "default", label: "默认顺序" },
  { id: "smart", label: "智能排序" },
  { id: "name", label: "按名称" },
  { id: "recent", label: "最近使用" },
  { id: "most", label: "启动最多" },
  { id: "size", label: "文件最大" },
];

const iconSize = computed(() => currentData.value.itemIconSize ?? state.settings.iconSize);
const isAllTools = computed(() => !currentCategory.value && state.section === "all");
const isReadOnlyView = computed(() => currentCategory.value?.categoryType === 3);
const aiClassifyLabel = computed(() => {
  if (!state.aiClassifying) return "AI 分类";
  if (state.aiClassifyTotal > 0) {
    return `AI 分析 ${state.aiClassifyDone}/${state.aiClassifyTotal}`;
  }
  return "AI 分析中…";
});
const aiRemarkLabel = computed(() => {
  if (!state.aiRemarking) return "AI 备注";
  const progress = state.aiRemarkProgress;
  if (progress && progress.total > 0) {
    return `AI 备注 ${progress.done}/${progress.total}`;
  }
  return "AI 备注中…";
});
const gridColumns = computed(
  () => currentData.value.itemColumns ?? state.settings.gridColumns ?? 0,
);
const minCardWidth = computed(() => Math.max(124, iconSize.value + 64));
const gridItemHeight = computed(() => Math.max(108, iconSize.value + 54));
const updateCount = computed(() => state.maintenance?.updatesAvailable ?? 0);

function categoryTypeLabel(type: number): string {
  if (type === 1) return "关联文件夹";
  if (type === 2) return "聚合分类";
  if (type === 3) return "内置程序";
  return "自定义分类";
}

function onQueryInput(event: Event) {
  library.setQuery((event.target as HTMLInputElement).value);
}

function clearQuery() {
  library.setQuery("");
  searchInput.value?.focus();
}

function onSortChange(event: Event) {
  library.setSort((event.target as HTMLSelectElement).value);
}

function toggleCategorySettings() {
  showCategorySettings.value = !showCategorySettings.value;
}

watch(
  () => state.categoryId,
  () => {
    showCategorySettings.value = false;
  },
);

watch(
  [
    () => state.categoryId,
    () => state.section,
    () => state.query,
    () => state.kind,
    currentView,
    currentSort,
  ],
  () => {
    library.clearSelection();
    nextTick(() => {
      contentRef.value?.scrollTo({ top: 0 });
    });
  },
);

function comboFromEvent(event: KeyboardEvent): string {
  const parts: string[] = [];
  if (event.ctrlKey) parts.push("Ctrl");
  if (event.altKey) parts.push("Alt");
  if (event.shiftKey) parts.push("Shift");
  if (event.metaKey) parts.push("Win");
  const key =
    event.key === " "
      ? "Space"
      : event.key.length === 1
        ? event.key.toUpperCase()
        : event.key;
  parts.push(key);
  return parts.join("+");
}

function matchCategoryShortcut(event: KeyboardEvent): boolean {
  const target = event.target as HTMLElement | null;
  if (
    target &&
    (target.tagName === "INPUT" ||
      target.tagName === "TEXTAREA" ||
      target.tagName === "SELECT" ||
      target.isContentEditable)
  ) {
    return false;
  }
  const combo = comboFromEvent(event).toLowerCase().replace(/\s+/g, "");
  const category = state.categories.find(
    (item) =>
      item.shortcutKey &&
      item.shortcutKey.toLowerCase().replace(/\s+/g, "") === combo,
  );
  if (!category) return false;
  event.preventDefault();
  library.activateCategory(category.id);
  return true;
}

onMounted(async () => {
  onDocumentClick = (event: MouseEvent) => {
    library.closeContextMenu();
    library.closeCategoryMenu();
    if (
      showCategorySettings.value &&
      settingsWrap.value &&
      !settingsWrap.value.contains(event.target as Node)
    ) {
      showCategorySettings.value = false;
    }
  };
  document.addEventListener("click", onDocumentClick);

  onKeydown = (event: KeyboardEvent) => {
    if (matchCategoryShortcut(event)) return;
    if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "k") {
      event.preventDefault();
      searchInput.value?.focus();
      searchInput.value?.select();
    }
    if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "n") {
      event.preventDefault();
      library.openAddItem();
    }
    if (event.key === "Escape") {
      if (state.aiPlanVisible) {
        library.closeAiPlan();
        return;
      }
      if (state.batchMove.visible) {
        library.closeBatchMove();
        return;
      }
      if (
        state.batchMode &&
        !state.settingsVisible &&
        !state.categoryDialog.visible &&
        !state.itemDialog.visible &&
        !state.confirm.visible
      ) {
        library.exitBatchMode();
        return;
      }
      library.closeContextMenu();
      library.closeCategoryMenu();
      library.cancelConfirm();
      showCategorySettings.value = false;
      if (state.settingsVisible) state.settingsVisible = false;
      if (state.categoryDialog.visible) library.closeCategoryDialog();
      if (state.itemDialog.visible) library.closeItemDialog();
    }
  };
  document.addEventListener("keydown", onKeydown);

  // 纯浏览器里跑 Vite 预览时没有 Tauri IPC，保留界面但不发请求
  if (!isTauri) {
    state.loading = false;
    return;
  }

  await library.loadSettings();
  library.refreshAll();
  unbindEvents = await library.bindEvents().catch(() => null);

  try {
    const { getCurrentWebview } = await import("@tauri-apps/api/webview");
    const unlisten = await getCurrentWebview().onDragDropEvent((event) => {
      if (event.payload.type === "drop" && event.payload.paths.length > 0) {
        library.addDroppedPaths(event.payload.paths);
      }
    });
    unbindDrop = unlisten;
  } catch {
    unbindDrop = null;
  }
});

onBeforeUnmount(() => {
  unbindEvents?.();
  unbindDrop?.();
  if (onDocumentClick) document.removeEventListener("click", onDocumentClick);
  if (onKeydown) document.removeEventListener("keydown", onKeydown);
});
</script>

<template>
  <div class="app-shell">
    <TitleBar />

    <div class="app-body">
      <Sidebar />

      <main class="main">
        <header class="toolbar">
          <div class="headline">
            <h1>{{ currentTitle }}</h1>
            <span v-if="currentCategory" class="category-type">
              {{ categoryTypeLabel(currentCategory.categoryType) }}
            </span>
            <span class="headline-sub">{{ currentSubtitle }}</span>
          </div>

          <div class="search">
            <Icon name="search" :size="16" />
            <input
              ref="searchInput"
              :value="state.query"
              type="text"
              placeholder="搜索名称、路径、备注或别名"
              spellcheck="false"
              @input="onQueryInput"
            />
            <button
              v-if="state.query"
              class="clear"
              type="button"
              aria-label="清空搜索"
              @click="clearQuery"
            >
              <Icon name="close" :size="13" />
            </button>
            <kbd v-else>Ctrl K</kbd>
          </div>

          <div class="toolbar-actions">
            <div ref="settingsWrap" class="category-settings-wrap">
              <button
                v-if="currentCategory"
                class="icon-btn"
                type="button"
                title="分类显示设置"
                :class="{ active: showCategorySettings }"
                @click.stop="toggleCategorySettings"
              >
                <Icon name="sliders" :size="17" />
              </button>
              <CategorySettingsPanel v-if="showCategorySettings && currentCategory" />
            </div>

            <button
              v-if="isAllTools"
              class="ai-btn"
              type="button"
              title="先生成可预览的 AI 分类计划：规则和缓存优先，低置信度需复核，应用后可撤销"
              :disabled="state.aiClassifying || state.aiRemarking || totalTools === 0"
              @click="library.aiClassifyAll"
            >
              <Icon name="spark" :size="15" />
              <span>{{ aiClassifyLabel }}</span>
            </button>

            <button
              class="ai-btn"
              type="button"
              title="为当前分类范围内的工具批量生成备注；开始前可选择增量补充或全量重写"
              :disabled="state.aiClassifying || state.aiRemarking || totalTools === 0"
              @click="library.openAiRemark()"
            >
              <Icon name="spark" :size="15" />
              <span>{{ aiRemarkLabel }}</span>
            </button>

            <button
              class="icon-btn"
              type="button"
              :title="
                isReadOnlyView
                  ? '「已安装程序」是内置只读分类，不能批量修改'
                  : state.batchMode
                    ? '退出批量选择'
                    : '批量选择'
              "
              :class="{ active: state.batchMode }"
              :disabled="isReadOnlyView && !state.batchMode"
              @click="library.toggleBatchMode()"
            >
              <Icon name="select" :size="17" />
            </button>

            <button
              class="icon-btn"
              type="button"
              title="全部重新扫描"
              :class="{ spinning: state.refreshing || scanningCount > 0 }"
              @click="library.scanAll"
            >
              <Icon name="refresh" :size="17" />
            </button>

            <div class="segmented" role="group" aria-label="视图切换">
              <button
                type="button"
                :class="{ on: currentView === 'grid' }"
                title="网格视图"
                @click="library.setView('grid')"
              >
                <Icon name="grid" :size="16" />
              </button>
              <button
                type="button"
                :class="{ on: currentView === 'list' }"
                title="列表视图"
                @click="library.setView('list')"
              >
                <Icon name="list" :size="16" />
              </button>
            </div>

            <button class="primary" type="button" @click="library.openAddItem()">
              <Icon name="plus" :size="16" :stroke-width="2" />
              <span>添加项目</span>
            </button>
          </div>
        </header>

        <div class="subbar">
          <div class="chips">
            <button
              v-for="kind in kinds"
              :key="kind.id"
              type="button"
              class="chip"
              :class="{ active: state.kind === kind.id }"
              @click="library.setKind(kind.id)"
            >
              {{ kind.label }}
            </button>
          </div>

          <div class="subbar-right">
            <span class="result-count">{{ visibleItems.length }} 个结果</span>
            <div class="select-wrap">
              <select :value="currentSort" aria-label="排序方式" @change="onSortChange">
                <option v-for="option in sortOptions" :key="option.id" :value="option.id">
                  {{ option.label }}
                </option>
              </select>
              <Icon name="chevron-down" :size="14" />
            </div>
          </div>
        </div>

        <div ref="contentRef" class="content" data-item-area>
          <div v-if="state.loading" class="skeleton-grid" aria-hidden="true">
            <div v-for="item in 9" :key="item" class="skeleton-card">
              <div class="skeleton-icon shimmer" />
              <div class="skeleton-line wide shimmer" />
              <div class="skeleton-line shimmer" />
            </div>
          </div>

          <div v-else-if="visibleItems.length === 0" class="empty-wrap">
            <EmptyState />
          </div>

          <VirtualCollection
            v-else-if="currentView === 'grid'"
            :items="visibleItems"
            :scroll-element="contentRef"
            :columns="gridColumns"
            :min-column-width="minCardWidth"
            :column-gap="8"
            :row-gap="8"
            :item-height="gridItemHeight"
            :overscan="3"
            :item-key="(item) => item.id"
          >
            <template #default="{ item, index }">
              <ToolCard :item="item" :index="index" :icon-size="iconSize" />
            </template>
          </VirtualCollection>

          <ToolList v-else :items="visibleItems" :scroll-element="contentRef" />
        </div>

        <div v-if="state.batchMode" class="batch-dock">
          <span class="batch-count">已选 <strong>{{ selectedCount }}</strong> 项</span>
          <span class="batch-hint">单击卡片选择，或全选当前视图</span>
          <div class="batch-actions">
            <button type="button" class="ghost" @click="library.toggleSelectAllVisible">
              {{ allVisibleSelected ? "取消全选" : "全选当前视图" }}
            </button>
            <button
              type="button"
              class="ghost"
              :disabled="selectedCount === 0 || state.batchBusy"
              @click="library.openBatchMove"
            >
              移动分类
            </button>
            <button
              type="button"
              class="danger"
              :disabled="selectedCount === 0 || state.batchBusy"
              @click="library.askBatchDelete"
            >
              删除
            </button>
            <button type="button" class="ghost" @click="library.exitBatchMode">退出</button>
          </div>
        </div>

        <footer class="statusbar">
          <span>
            {{ visibleItems.length }} 个结果
            <span class="dot">·</span>
            {{ state.categories.length }} 个分类
            <span class="dot">·</span>
            {{ totalSources }} 个关联文件夹
            <span v-if="scanningCount > 0" class="status-scan">
              <span class="dot">·</span>
              <span class="spinner" />
              {{ scanningLabel }} · 已发现 {{ scanningFound }} 个可执行文件
            </span>
          </span>
          <button
            v-if="updateCount > 0"
            class="status-update"
            type="button"
            title="查看可更新应用"
            @click="state.settingsVisible = true"
          >
            <span class="dot">·</span>
            {{ updateCount }} 个应用可更新
          </button>
        </footer>
      </main>
    </div>

    <ContextMenu />
    <CategoryMenu />
    <CategoryDialog />
    <ItemDialog />
    <SettingsDialog />
    <BatchMoveDialog />
    <AiClassifyDialog />
    <AiRemarkDialog />
    <Toast />
    <ConfirmDialog />
  </div>
</template>

<style scoped>
.app-shell {
  display: grid;
  grid-template-rows: 44px minmax(0, 1fr);
  height: 100vh;
  overflow: hidden;
  border: 1px solid var(--window-border);
  border-radius: var(--window-radius);
  background:
    radial-gradient(900px 520px at 12% -12%, color-mix(in srgb, var(--accent) 8%, transparent), transparent 62%),
    var(--window-glass);
  box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.07);
}

:global(html[data-maximized="true"]) .app-shell {
  border-color: transparent;
  border-radius: 0;
}

.app-body {
  display: grid;
  grid-template-columns: 248px minmax(0, 1fr);
  min-height: 0;
}

.main {
  display: flex;
  flex-direction: column;
  min-width: 0;
  min-height: 0;
  background: color-mix(in srgb, var(--bg) 8%, transparent);
}

.toolbar {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 12px 22px 8px;
}

.headline {
  display: flex;
  align-items: center;
  gap: 8px;
  flex: 1;
  min-width: 0;
}

.category-type {
  flex-shrink: 0;
  padding: 2px 7px;
  border: 1px solid var(--accent-line);
  border-radius: 999px;
  background: var(--accent-soft);
  color: var(--accent);
  font-size: 12px;
  font-weight: 700;
  letter-spacing: 0.08em;
  text-transform: uppercase;
}

.headline h1 {
  flex-shrink: 0;
  max-width: 54%;
  margin: 0;
  overflow: hidden;
  font-size: 20px;
  font-weight: 680;
  letter-spacing: -0.03em;
  line-height: 1.1;
  text-overflow: ellipsis;
  white-space: nowrap;
  text-shadow: var(--text-shadow);
}

.headline-sub {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  color: var(--text-dim);
  font-size: 13px;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.search {
  display: flex;
  align-items: center;
  gap: 8px;
  width: min(278px, 25vw);
  height: 32px;
  padding: 0 9px;
  border: 1px solid var(--border);
  border-radius: 8px;
  background: var(--surface);
  color: var(--text-dim);
  transition: border-color 160ms ease, background 160ms ease;
}

.search:focus-within {
  border-color: var(--accent-line);
  background: color-mix(in srgb, var(--text) 8%, transparent);
}

.search input {
  flex: 1;
  min-width: 0;
  border: 0;
  outline: none;
  background: transparent;
  color: var(--text);
  font: inherit;
  font-size: 13.5px;
}

.search input::placeholder {
  color: var(--text-dim);
}

.search kbd {
  padding: 2px 5px;
  border: 1px solid var(--border);
  border-radius: 5px;
  color: var(--text-dim);
  font-family: inherit;
  font-size: 12px;
  white-space: nowrap;
}

.search .clear {
  display: grid;
  place-items: center;
  width: 18px;
  height: 18px;
  padding: 0;
  border: 0;
  border-radius: 5px;
  background: var(--surface-hover);
  color: var(--text-muted);
  cursor: pointer;
}

.search .clear:hover {
  color: var(--text);
}

.toolbar-actions {
  display: flex;
  align-items: center;
  gap: 7px;
}

.category-settings-wrap {
  position: relative;
}

.icon-btn {
  display: grid;
  place-items: center;
  width: 32px;
  height: 32px;
  padding: 0;
  border: 1px solid transparent;
  border-radius: 8px;
  background: var(--surface);
  color: var(--text-muted);
  cursor: pointer;
  transition: all 140ms ease;
}

.icon-btn:hover,
.icon-btn.active {
  background: var(--surface-hover);
  color: var(--text);
}

.icon-btn.spinning :deep(.icon) {
  animation: spin 1.1s linear infinite;
}

.ai-btn {
  display: flex;
  align-items: center;
  gap: 6px;
  height: 32px;
  padding: 0 11px;
  border: 1px solid var(--border);
  border-radius: 8px;
  background: var(--surface);
  color: var(--text);
  font: inherit;
  font-size: 13.5px;
  font-weight: 500;
  white-space: nowrap;
  cursor: pointer;
  transition: background 140ms ease;
}

.ai-btn:hover:not(:disabled) {
  background: var(--surface-hover);
}

.ai-btn:disabled {
  opacity: 0.55;
  cursor: default;
}

.segmented {
  display: flex;
  gap: 2px;
  padding: 2px;
  border: 0;
  border-radius: 8px;
  background: var(--surface);
}

.segmented button {
  display: grid;
  place-items: center;
  width: 29px;
  height: 26px;
  padding: 0;
  border: 0;
  border-radius: 6px;
  background: transparent;
  color: var(--text-dim);
  cursor: pointer;
  transition: all 140ms ease;
}

.segmented button:hover {
  color: var(--text);
}

.segmented button.on {
  background: color-mix(in srgb, var(--text) 17%, transparent);
  color: var(--text);
}

.primary {
  display: flex;
  align-items: center;
  gap: 6px;
  height: 32px;
  padding: 0 13px;
  border: 0;
  border-radius: 8px;
  background: var(--accent);
  color: #ffffff;
  font: inherit;
  font-size: 13.5px;
  font-weight: 600;
  white-space: nowrap;
  cursor: pointer;
  transition: filter 140ms ease, transform 140ms ease;
}

.primary:hover {
  filter: brightness(1.08);
}

.primary:active {
  filter: brightness(0.94);
}

.subbar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  padding: 2px 22px 9px;
  border-bottom: 1px solid var(--border);
}

.chips {
  display: flex;
  gap: 4px;
  flex-wrap: wrap;
}

.chip {
  height: 24px;
  padding: 0 9px;
  border: 1px solid transparent;
  border-radius: 7px;
  background: transparent;
  color: var(--text-dim);
  font: inherit;
  font-size: 13px;
  cursor: pointer;
  transition: all 140ms ease;
}

.chip:hover {
  color: var(--text-muted);
  background: var(--surface);
}

.chip.active {
  border-color: transparent;
  background: color-mix(in srgb, var(--text) 13%, transparent);
  color: var(--text);
  font-weight: 600;
}

.subbar-right {
  display: flex;
  align-items: center;
  gap: 12px;
}

.result-count {
  color: var(--text-dim);
  font-size: 13px;
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}

.select-wrap {
  position: relative;
  display: flex;
  align-items: center;
}

.select-wrap select {
  height: 26px;
  padding: 0 23px 0 8px;
  border: 1px solid var(--border);
  border-radius: 7px;
  outline: none;
  appearance: none;
  background: var(--surface);
  color: var(--text-muted);
  font: inherit;
  font-size: 13px;
  cursor: pointer;
}

.select-wrap select:hover {
  border-color: var(--accent-line);
}

.select-wrap select option {
  background: var(--bg-elevated);
  color: var(--text);
}

.select-wrap :deep(.icon) {
  position: absolute;
  right: 7px;
  pointer-events: none;
  color: var(--text-dim);
}

.spinner {
  width: 9px;
  height: 9px;
  border: 1.5px solid var(--accent-soft);
  border-top-color: var(--accent);
  border-radius: 50%;
  animation: spin 900ms linear infinite;
}

.status-scan {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  color: var(--text-muted);
  white-space: nowrap;
}

.content {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  overflow-anchor: none;
  padding: 12px 22px 20px;
}

.empty-wrap {
  height: 100%;
  min-height: 360px;
}

.skeleton-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(160px, 1fr));
  gap: 10px;
}

.skeleton-card {
  height: 132px;
  padding: 12px;
  border: 1px solid var(--border);
  border-radius: var(--radius-lg);
  background: var(--surface);
}

.skeleton-icon {
  width: 54px;
  height: 54px;
  border-radius: 12px;
  background: var(--surface-hover);
}

.skeleton-line {
  width: 60%;
  height: 9px;
  margin-top: 9px;
  border-radius: 5px;
  background: var(--surface-hover);
}

.skeleton-line.wide {
  width: 82%;
  margin-top: 8px;
}

.batch-dock {
  display: flex;
  align-items: center;
  gap: 12px;
  height: 46px;
  padding: 0 22px;
  border-top: 1px solid var(--border);
  background: color-mix(in srgb, var(--bg-elevated) 88%, transparent);
}

.batch-count {
  flex: 0 0 auto;
  color: var(--text);
  font-size: 13.5px;
  font-variant-numeric: tabular-nums;
}

.batch-count strong {
  color: var(--accent);
  font-size: 15px;
}

.batch-hint {
  min-width: 0;
  overflow: hidden;
  color: var(--text-dim);
  font-size: 13px;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.batch-actions {
  display: flex;
  gap: 6px;
  margin-left: auto;
}

.batch-actions button {
  height: 28px;
  padding: 0 11px;
  border: 1px solid var(--border);
  border-radius: 7px;
  background: transparent;
  color: var(--text-muted);
  font: inherit;
  font-size: 13px;
  cursor: pointer;
}

.batch-actions button:hover:not(:disabled) {
  border-color: var(--accent-line);
  background: var(--accent-soft);
  color: var(--accent);
}

.batch-actions .danger {
  border-color: color-mix(in srgb, var(--danger) 35%, transparent);
  color: var(--danger);
}

.batch-actions .danger:hover:not(:disabled) {
  background: color-mix(in srgb, var(--danger) 12%, transparent);
  color: var(--danger);
}

.batch-actions button:disabled {
  opacity: 0.45;
  cursor: not-allowed;
}

.statusbar {
  display: flex;
  align-items: center;
  justify-content: flex-start;
  height: 28px;
  padding: 0 22px;
  border-top: 1px solid var(--border);
  background: transparent;
  color: var(--text-dim);
  font-size: 12.5px;
  font-variant-numeric: tabular-nums;
  overflow: hidden;
}

.statusbar > span {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.statusbar .dot {
  margin: 0 4px;
  opacity: 0.5;
}

.status-update {
  flex-shrink: 0;
  padding: 0;
  border: 0;
  background: transparent;
  color: #fbbf24;
  font: inherit;
  font-weight: 600;
  cursor: pointer;
  white-space: nowrap;
}

.status-update:hover {
  text-decoration: underline;
}

@media (max-width: 1200px) {
  .search {
    width: 220px;
  }
}

@media (max-width: 1020px) {
  .app-body {
    grid-template-columns: 216px minmax(0, 1fr);
  }

  .primary span {
    display: none;
  }
}
</style>
