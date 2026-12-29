import { computed, reactive } from "vue";
import { api } from "@/api";
import type {
  AiApplyResult,
  AiClassifyOptions,
  AiClassifyPlan,
  AiClassifyProgress,
  AiDecision,
  AiItemContext,
  AiRemarkOptions,
  AiRemarkProgress,
  AiRemarkSummary,
  AppSettings,
  Category,
  CategoryData,
  CategoryInput,
  Item,
  ItemFilter,
  ItemInput,
  MaintenanceState,
  Source,
} from "@/api/types";
import { applyTheme } from "@/theme";
import { baseName, parentName } from "@/utils/format";
import { pushToast } from "./toast";

export type Section = "all" | "favorites" | "recent";
export type ViewMode = "grid" | "list";

const VIEW_KEY = "launchdeck:view";
const initialView: ViewMode =
  localStorage.getItem(VIEW_KEY) === "list" ? "list" : "grid";

export const DEFAULT_SETTINGS: AppSettings = {
  theme: "dark",
  accent: "#0a84ff",
  backgroundImage: null,
  backgroundOpacity: 0.22,
  rounded: true,
  fontShadow: false,
  language: "zh",
  startup: false,
  closeToTray: true,
  alwaysTop: false,
  hideOnBlur: false,
  lockSize: false,
  skipTaskbar: false,
  doubleClickOpen: false,
  openAfterLaunch: false,
  hideItemName: false,
  showItemPath: true,
  gridColumns: 0,
  iconSize: 54,
  quickSearchEnabled: true,
  quickSearchShortcut: "Ctrl+Alt+Space",
  mainShortcut: "",
  checkInvalid: true,
  recordOpenCount: true,
  autoMaintenance: true,
  updateUrl: null,
  aiEnabled: false,
  aiBaseUrl: "",
  aiApiKey: "",
  aiModel: "",
  aiTimeoutSecs: 90,
  aiClassifyMode: "incremental",
  aiAllowNewCategories: true,
  aiMaxNewCategories: 8,
  aiConfidenceThreshold: 0.6,
  aiRuleFirst: true,
  aiCacheEnabled: true,
  aiIncludeInstalled: true,
  aiPrivacyMode: "full",
  aiReviewBeforeApply: true,
  aiClassifyModel: "",
  aiRemarkModel: "",
};

export function defaultCategoryData(): CategoryData {
  return {
    icon: null,
    itemLayout: "grid",
    itemSort: "default",
    itemColumns: null,
    itemIconSize: null,
    itemShowOnly: "all",
    fixed: false,
    aggregateItemCount: 24,
    excludeSearch: false,
    associateFolderPath: null,
    associateFolderHidden: null,
  };
}

export const state = reactive({
  sources: [] as Source[],
  categories: [] as Category[],
  items: [] as Item[],
  settings: { ...DEFAULT_SETTINGS } as AppSettings,
  settingsLoaded: false,
  loading: true,
  refreshing: false,
  section: "all" as Section,
  categoryId: null as number | null,
  query: "",
  kind: "all",
  sort: "default",
  view: initialView,
  expandedCategories: {} as Record<number, boolean>,
  scanning: {} as Record<number, number>,
  dragItemId: null as number | null,
  dragOverCategory: null as number | null,
  dragOverItem: null as number | null,
  dragOverAfter: false,
  contextMenu: {
    visible: false,
    x: 0,
    y: 0,
    item: null as Item | null,
  },
  categoryMenu: {
    visible: false,
    x: 0,
    y: 0,
    category: null as Category | null,
  },
  itemDialog: {
    visible: false,
    editing: null as Item | null,
    categoryId: null as number | null,
  },
  categoryDialog: {
    visible: false,
    editing: null as Category | null,
    parentId: null as number | null,
  },
  settingsVisible: false,
  batchMode: false,
  selectedIds: [] as number[],
  batchBusy: false,
  batchMove: {
    visible: false,
  },
  aiClassifying: false,
  aiClassifyDone: 0,
  aiClassifyTotal: 0,
  aiPlanVisible: false,
  aiPlanLoading: false,
  aiPlanApplying: false,
  aiPlan: null as AiClassifyPlan | null,
  aiPlanResult: null as AiApplyResult | null,
  aiPlanError: "",
  aiPlanProgress: null as AiClassifyProgress | null,
  aiStartOptions: {} as AiClassifyOptions,
  aiLastAppliedRunId: null as string | null,
  aiLastAppliedPlan: null as AiClassifyPlan | null,
  aiRemarking: false,
  aiRemarkVisible: false,
  aiRemarkSummary: null as AiRemarkSummary | null,
  aiRemarkError: "",
  aiRemarkProgress: null as AiRemarkProgress | null,
  aiRemarkScope: {
    categoryId: null as number | null,
    categoryName: "",
    favoritesOnly: false,
    recentOnly: false,
  },
  totalToolCount: 0,
  invalidCount: 0,
  maintenance: null as MaintenanceState | null,
  maintenanceRunning: false,
  confirm: {
    visible: false,
    title: "",
    message: "",
    confirmText: "确认",
    danger: true,
    action: null as null | (() => void | Promise<void>),
  },
});

let loadSequence = 0;
let queryTimer: number | undefined;
let refreshTimer: number | undefined;
const dirtyTimers = new Map<number, number>();

export const isTauri = "__TAURI_INTERNALS__" in window;

function buildFilter(): ItemFilter {
  return {
    categoryId: state.categoryId,
    includeDescendants: true,
    favoritesOnly: state.section === "favorites",
    recentOnly: state.section === "recent",
    query: state.query.trim() || undefined,
    kind: state.kind,
    sort: state.section === "recent" ? "recent" : currentSort.value,
  };
}

async function refreshSources() {
  try {
    state.sources = await api.listSources();
  } catch (error) {
    pushToast(`读取扫描源失败：${String(error)}`, "error");
  }
}

async function refreshCategories() {
  try {
    state.categories = await api.listCategories();
  } catch (error) {
    pushToast(`读取分类失败：${String(error)}`, "error");
  }
  try {
    state.totalToolCount = await api.countUniqueItems();
  } catch {
    state.totalToolCount = 0;
  }
}

async function loadItems(silent = false) {
  const sequence = ++loadSequence;
  if (!silent) state.refreshing = true;

  try {
    const items = await api.listItems(buildFilter());
    if (sequence === loadSequence) {
      state.items = items;
      const available = new Set(items.map((item) => item.id));
      state.selectedIds = state.selectedIds.filter((id) => available.has(id));
    }
  } catch (error) {
    if (sequence === loadSequence) pushToast(`读取项目失败：${String(error)}`, "error");
  } finally {
    if (sequence === loadSequence) {
      state.refreshing = false;
      state.loading = false;
    }
  }
}

async function refreshAiUndoState() {
  try {
    state.aiLastAppliedRunId = await api.aiLatestAppliedRun();
  } catch {
    // 查询失败不影响主流程，设置页只是暂时不展示撤销入口。
  }
}

async function refreshMaintenance() {
  if (!isTauri) return;
  try {
    state.maintenance = await api.getMaintenanceState();
  } catch {
    // 维护状态读取失败不打断主流程，设置页会显示“尚未检测”。
  }
}

async function runMaintenanceNow() {
  if (!isTauri || state.maintenanceRunning) return;
  state.maintenanceRunning = true;
  try {
    const result = await api.runMaintenanceNow();
    state.maintenance = result;
  } catch (error) {
    pushToast(String(error), "error");
  } finally {
    state.maintenanceRunning = false;
  }
}

async function refreshAll() {
  if (!isTauri) {
    state.loading = false;
    return;
  }
  await Promise.all([
    refreshSources(),
    refreshCategories(),
    loadItems(),
    refreshAiUndoState(),
    refreshMaintenance(),
  ]);
  state.loading = false;
}

function scheduleRefresh() {
  window.clearTimeout(refreshTimer);
  refreshTimer = window.setTimeout(() => {
    refreshSources();
    refreshCategories();
    loadItems(true);
  }, 300);
}

function selectSection(section: Section) {
  state.section = section;
  state.categoryId = null;
  state.sort = "default";
  loadItems();
}

function selectCategory(categoryId: number) {
  state.section = "all";
  state.categoryId = state.categoryId === categoryId ? null : categoryId;
  loadItems();
}

function activateCategory(categoryId: number) {
  state.section = "all";
  state.categoryId = categoryId;
  loadItems();
}

function setKind(kind: string) {
  state.kind = kind;
  loadItems();
}

async function updateCategoryData(patch: Partial<CategoryData>) {
  const category = currentCategory.value;
  if (!category) {
    if (patch.itemSort) {
      state.sort = patch.itemSort;
      loadItems();
    }
    if (patch.itemLayout) {
      state.view = patch.itemLayout;
      localStorage.setItem(VIEW_KEY, patch.itemLayout);
    }
    return;
  }
  const next = { ...category.data, ...patch };
  const updated = await api.updateCategoryData(category.id, next);
  const index = state.categories.findIndex((item) => item.id === category.id);
  if (index >= 0) state.categories[index] = updated;
  await loadItems(true);
}

async function setSort(sort: string) {
  if (state.categoryId) {
    await updateCategoryData({ itemSort: sort as CategoryData["itemSort"] });
  } else {
    state.sort = sort;
    loadItems();
  }
}

async function setView(view: ViewMode) {
  state.view = view;
  localStorage.setItem(VIEW_KEY, view);
  if (state.categoryId) {
    await updateCategoryData({ itemLayout: view });
  }
}

function setQuery(value: string) {
  state.query = value;
  window.clearTimeout(queryTimer);
  queryTimer = window.setTimeout(() => loadItems(true), 200);
}

function toggleCategoryExpanded(categoryId: number) {
  state.expandedCategories[categoryId] = !state.expandedCategories[categoryId];
}

async function loadSettings() {
  if (!isTauri) {
    applyTheme(state.settings);
    return;
  }
  try {
    state.settings = await api.getSettings();
    applyTheme(state.settings);
  } catch (error) {
    pushToast(`读取设置失败：${String(error)}`, "error");
  }
  state.settingsLoaded = true;
}

async function saveSettings(settings: AppSettings) {
  try {
    const result = await api.saveSettings(settings);
    state.settings = result.settings;
    applyTheme(state.settings);
    const shortcutErrors = result.shortcutErrors ?? [];
    if (shortcutErrors.length > 0) {
      pushToast(`设置已保存，但${shortcutErrors.join("；")}`, "error");
    } else {
      pushToast("设置已保存", "info");
    }
  } catch (error) {
    pushToast(String(error), "error");
    throw error;
  }
}

async function addSource() {
  try {
    const path = await api.pickFolder();
    if (!path) return;
    const existed = state.sources.some(
      (source) => source.path.toLowerCase() === path.toLowerCase(),
    );
    const source = await api.addSource(path);
    pushToast(existed ? "文件夹已在库中，正在重新扫描" : "文件夹已添加，正在自动收集", "info");
    await Promise.all([refreshSources(), refreshCategories()]);
    if (source.categoryId) selectCategory(source.categoryId);
  } catch (error) {
    pushToast(String(error), "error");
  }
}

async function createFolderCategory() {
  await addSource();
}

function askRemoveSource(source: Source) {
  showConfirm({
    title: "移除扫描文件夹",
    message: `将移除「${baseName(source.path)}」以及它关联的分类，该文件夹下已收录的 ${source.toolCount} 个项目也会从库中移除。磁盘上的文件不会被删除。`,
    confirmText: "移除",
    action: async () => {
      await api.removeSource(source.id);
      if (state.categoryId === source.categoryId) state.categoryId = null;
      await Promise.all([refreshSources(), refreshCategories(), loadItems(true)]);
      pushToast("已移除扫描文件夹", "info");
    },
  });
}

async function rescanSource(sourceId: number) {
  try {
    await api.rescanSource(sourceId);
    pushToast("已开始重新扫描", "info");
  } catch (error) {
    pushToast(String(error), "error");
  }
}

async function scanAll() {
  try {
    await api.scanAll();
    pushToast("已开始刷新所有文件夹", "info");
  } catch (error) {
    pushToast(String(error), "error");
  }
}

async function openSourceFolder(sourceId: number) {
  try {
    await api.openSourceFolder(sourceId);
  } catch (error) {
    pushToast(String(error), "error");
  }
}

function categoryTypeOf(categoryId: number | null | undefined): number | null {
  if (categoryId === null || categoryId === undefined) return null;
  return state.categories.find((category) => category.id === categoryId)?.categoryType ?? null;
}

function isInstalledCategory(categoryId: number | null | undefined): boolean {
  return categoryTypeOf(categoryId) === 3;
}

function isInstalledItem(item: Item): boolean {
  return isInstalledCategory(item.categoryId);
}

function canModifyItem(item: Item): boolean {
  return !isInstalledItem(item);
}

function openAddItem(categoryId?: number | null) {
  if (state.categories.length === 0) {
    openCategoryDialog(null, null);
    pushToast("请先创建一个分类", "info");
    return;
  }
  const current = state.categories.find(
    (category) =>
      category.id === state.categoryId &&
      category.categoryType !== 2 &&
      category.categoryType !== 3,
  );
  const targetCategory =
    categoryId ??
    current?.id ??
    state.categories.find((category) => category.name === "未分类" && category.categoryType !== 2)
      ?.id ??
    state.categories.find(
      (category) => category.categoryType !== 2 && category.categoryType !== 3,
    )?.id ??
    null;
  state.itemDialog = { visible: true, editing: null, categoryId: targetCategory };
}

function openEditItem(item: Item) {
  if (isInstalledItem(item)) {
    pushToast("「已安装程序」是内置只读分类，不能编辑其中的项目", "error");
    return;
  }
  state.itemDialog = { visible: true, editing: item, categoryId: item.categoryId };
}

function closeItemDialog() {
  state.itemDialog.visible = false;
  state.itemDialog.editing = null;
}

async function saveItem(input: ItemInput, editing: Item | null) {
  if (editing && !canModifyItem(editing)) {
    pushToast("「已安装程序」是内置只读分类，不能编辑其中的项目", "error");
    return;
  }
  if (isInstalledCategory(input.categoryId)) {
    pushToast("不能把项目放入内置「已安装程序」分类", "error");
    return;
  }
  try {
    if (editing) await api.updateItem(editing.id, input);
    else await api.addItem(input);
    closeItemDialog();
    await Promise.all([refreshCategories(), loadItems(true)]);
    pushToast(editing ? "项目已更新" : "项目已添加", "info");
  } catch (error) {
    pushToast(String(error), "error");
    throw error;
  }
}

async function askDeleteItem(item: Item) {
  if (!canModifyItem(item)) {
    pushToast("「已安装程序」是内置只读分类，不能移除其中的项目", "error");
    return;
  }
  showConfirm({
    title: "从库中移除",
    message: `将「${item.name}」从工具库中移除，不会删除磁盘上的文件。自动扫描的项目下次扫描时可能再次出现。`,
    confirmText: "移除",
    action: async () => {
      await api.deleteItem(item.id);
      state.items = state.items.filter((entry) => entry.id !== item.id);
      await Promise.all([refreshCategories(), refreshSources()]);
      await refreshInvalidCount();
      pushToast("已从库中移除", "info");
    },
  });
}

function toggleBatchMode(force?: boolean) {
  if (state.batchBusy) return;
  if (isInstalledCategory(state.categoryId)) {
    pushToast("「已安装程序」是内置只读分类，不能批量修改", "error");
    return;
  }
  const next = force ?? !state.batchMode;
  state.batchMode = next;
  state.selectedIds = [];
  if (!next) state.batchMove.visible = false;
}

function exitBatchMode() {
  if (state.batchBusy) return;
  state.batchMode = false;
  state.selectedIds = [];
  state.batchMove.visible = false;
}

function clearSelection() {
  state.selectedIds = [];
}

function toggleItemSelection(item: Item) {
  if (!state.batchMode || state.batchBusy) return;
  if (!canModifyItem(item)) {
    pushToast("内置「已安装程序」项目不能批量选择", "error");
    return;
  }
  const index = state.selectedIds.indexOf(item.id);
  if (index >= 0) state.selectedIds.splice(index, 1);
  else state.selectedIds.push(item.id);
}

function toggleSelectAllVisible() {
  const ids = visibleItems.value
    .filter((item) => canModifyItem(item))
    .map((item) => item.id);
  if (ids.length === 0) return;
  const allSelected = ids.every((id) => state.selectedIds.includes(id));
  state.selectedIds = allSelected ? [] : ids;
}

function openBatchMove() {
  if (!state.batchMode || state.selectedIds.length === 0 || state.batchBusy) return;
  state.batchMove.visible = true;
}

function closeBatchMove() {
  if (state.batchBusy) return;
  state.batchMove.visible = false;
}

async function batchMoveItems(categoryId: number) {
  const ids = [...state.selectedIds];
  if (ids.length === 0 || state.batchBusy) return;
  if (isInstalledCategory(categoryId)) {
    pushToast("不能把项目移动到内置「已安装程序」分类", "error");
    return;
  }
  const target = state.categories.find((category) => category.id === categoryId);
  state.batchBusy = true;
  try {
    const moved = await api.moveItems(ids, categoryId);
    state.batchMove.visible = false;
    state.batchMode = false;
    state.selectedIds = [];
    await Promise.all([refreshCategories(), refreshSources(), loadItems(true)]);
    pushToast(
      moved > 0
        ? `已移动 ${moved} 个项目到「${target?.name ?? "目标分类"}」`
        : "所选项目已在目标分类中",
      "info",
    );
  } catch (error) {
    pushToast(String(error), "error");
  } finally {
    state.batchBusy = false;
  }
}

function askBatchDelete() {
  const ids = [...state.selectedIds];
  if (ids.length === 0 || state.batchBusy) return;
  const selectedItems = state.items.filter((item) => ids.includes(item.id));
  if (selectedItems.some((item) => isInstalledItem(item))) {
    pushToast("内置「已安装程序」项目不能移除", "error");
    return;
  }
  const dedupe = selectionUsesDedupe.value;
  showConfirm({
    title: `移除 ${ids.length} 个项目`,
    message: `将把所选项目从工具库中移除，不会删除磁盘上的文件。${
      dedupe ? "当前视图会去重，同一目标的隐藏重复记录也会一起移除。" : ""
    }自动扫描的项目下次扫描时可能再次出现。`,
    confirmText: "移除",
    action: async () => {
      state.batchBusy = true;
      try {
        const removed = await api.deleteItems(ids, dedupe);
        state.batchMode = false;
        state.selectedIds = [];
        await Promise.all([refreshCategories(), refreshSources(), loadItems(true)]);
        await refreshInvalidCount();
        pushToast(`已移除 ${removed} 个项目`, "info");
      } finally {
        state.batchBusy = false;
      }
    },
  });
}

async function refreshInvalidCount() {
  if (!isTauri) {
    state.invalidCount = 0;
    return;
  }
  try {
    state.invalidCount = await api.countInvalidItems();
  } catch {
    state.invalidCount = 0;
  }
}

function cleanupInvalidItems() {
  if (!isTauri || state.batchBusy) return;
  void api
    .countInvalidItems()
    .then((count) => {
      state.invalidCount = count;
      if (count === 0) {
        pushToast("没有需要清理的失效项目", "info");
        return;
      }
      showConfirm({
        title: "清理失效项目",
        message: `检测到 ${count} 个手动添加的项目，目标路径已经不存在。清理只会移除这些记录，不会删除磁盘文件，且无法恢复。`,
        confirmText: "清理",
        action: async () => {
          state.batchBusy = true;
          try {
            const removed = await api.cleanupInvalidItems();
            await Promise.all([refreshCategories(), refreshSources(), loadItems(true)]);
            state.invalidCount = 0;
            state.selectedIds = [];
            pushToast(`已清理 ${removed} 个失效项目`, "info");
          } finally {
            state.batchBusy = false;
          }
        },
      });
    })
    .catch((error) => pushToast(String(error), "error"));
}

async function launchItem(item: Item) {
  try {
    await api.launchItem(item.id);
    if (state.settings.recordOpenCount) {
      item.openCount += 1;
      item.lastOpen = Date.now();
    }
    pushToast(`已启动 ${item.name}`);
    if (state.settings.openAfterLaunch && isTauri) {
      const { getCurrentWindow } = await import("@tauri-apps/api/window");
      await getCurrentWindow().hide();
    }
    if (state.section === "recent" || currentSort.value === "recent" || currentSort.value === "most") {
      loadItems(true);
    }
  } catch (error) {
    pushToast(String(error), "error");
  }
}

async function revealItem(item: Item) {
  try {
    await api.revealItem(item.id);
  } catch (error) {
    pushToast(String(error), "error");
  }
}

async function toggleFavorite(item: Item) {
  try {
    item.favorite = await api.toggleFavorite(item.id);
    pushToast(item.favorite ? "已加入收藏" : "已取消收藏", "info");
    if (state.section === "favorites") loadItems(true);
    await refreshCategories();
  } catch (error) {
    pushToast(String(error), "error");
  }
}

async function copyText(value: string, success = "已复制") {
  try {
    await navigator.clipboard.writeText(value);
    pushToast(success, "info");
  } catch {
    const textarea = document.createElement("textarea");
    textarea.value = value;
    textarea.style.position = "fixed";
    textarea.style.opacity = "0";
    document.body.appendChild(textarea);
    textarea.select();
    document.execCommand("copy");
    document.body.removeChild(textarea);
    pushToast(success, "info");
  }
}

function showContextMenuAt(item: Item, x: number, y: number) {
  const width = 230;
  const height = 342;
  state.contextMenu = {
    visible: true,
    x: Math.min(x, window.innerWidth - width - 12),
    y: Math.min(y, window.innerHeight - height - 12),
    item,
  };
}

function openContextMenu(item: Item, event: MouseEvent) {
  event.preventDefault();
  showContextMenuAt(item, event.clientX, event.clientY);
}

function closeContextMenu() {
  state.contextMenu.visible = false;
}

function openCategoryMenu(category: Category, event: MouseEvent) {
  event.preventDefault();
  event.stopPropagation();
  state.categoryMenu = {
    visible: true,
    x: Math.min(event.clientX, window.innerWidth - 222),
    y: Math.min(event.clientY, window.innerHeight - 380),
    category,
  };
}

function closeCategoryMenu() {
  state.categoryMenu.visible = false;
}

function openCategoryDialog(parentId: number | null = null, category: Category | null = null) {
  state.categoryDialog = { visible: true, editing: category, parentId };
}

function closeCategoryDialog() {
  state.categoryDialog.visible = false;
  state.categoryDialog.editing = null;
}

async function saveCategory(input: CategoryInput, editing: Category | null) {
  try {
    if (editing) await api.updateCategory(editing.id, input);
    else await api.createCategory(input);
    closeCategoryDialog();
    await Promise.all([refreshCategories(), refreshSources(), loadItems(true)]);
    pushToast(editing ? "分类已更新" : "分类已创建", "info");
  } catch (error) {
    pushToast(String(error), "error");
    throw error;
  }
}

async function moveCategory(category: Category, direction: number) {
  try {
    await api.moveCategory(category.id, direction);
    await refreshCategories();
  } catch (error) {
    pushToast(String(error), "error");
  }
}

async function toggleFixedCategory(category: Category) {
  try {
    await updateCategoryDataById(category.id, { fixed: !category.data.fixed });
    await refreshCategories();
  } catch (error) {
    pushToast(String(error), "error");
  }
}

async function updateCategoryDataById(categoryId: number, patch: Partial<CategoryData>) {
  const category = state.categories.find((item) => item.id === categoryId);
  if (!category) return;
  const updated = await api.updateCategoryData(categoryId, {
    ...category.data,
    ...patch,
  });
  const index = state.categories.findIndex((item) => item.id === categoryId);
  if (index >= 0) state.categories[index] = updated;
}

function askDeleteCategory(category: Category) {
  showConfirm({
    title: "删除分类",
    message: `将删除「${category.name}」以及它的子分类和 ${category.itemCount} 个项目，磁盘上的文件不会被删除。`,
    confirmText: "删除",
    action: async () => {
      await api.deleteCategory(category.id);
      if (state.categoryId === category.id) state.categoryId = null;
      await Promise.all([refreshCategories(), refreshSources(), loadItems(true)]);
      pushToast("分类已删除", "info");
    },
  });
}

function resetNormalCategories(onDone?: () => void) {
  const categories = state.categories.filter(
    (category) =>
      category.categoryType === 0 &&
      category.name.trim() !== "未分类",
  );
  if (categories.length === 0) {
    pushToast("没有可清理的普通分类", "info");
    return;
  }
  showConfirm({
    title: "清空普通分类",
    message: `将删除 ${categories.length} 个普通分类，并把其中的项目移到「未分类」。磁盘文件不会被删除，文件夹和「已安装程序」分类会保留。`,
    confirmText: "清空分类",
    action: async () => {
      const result = await api.clearNormalCategories();
      state.categoryId = null;
      await Promise.all([refreshCategories(), refreshSources(), loadItems(true)]);
      pushToast(
        `已删除 ${result.categories} 个分类，${result.items} 个项目已移到「未分类」`,
        "info",
      );
      onDone?.();
    },
  });
}

function canDropOnCategory(categoryId: number): boolean {
  const category = state.categories.find((entry) => entry.id === categoryId);
  if (!category) return false;
  return category.categoryType !== 2 && category.categoryType !== 3;
}

async function dropItemOnCategory(itemId: number, categoryId: number) {
  const dragged = state.items.find((item) => item.id === itemId);
  if (!dragged) return;
  if (!canModifyItem(dragged)) {
    pushToast("内置「已安装程序」项目不能移动", "error");
    return;
  }
  if (isInstalledCategory(categoryId)) {
    pushToast("不能把项目移动到内置「已安装程序」分类", "error");
    return;
  }
  const category = state.categories.find((entry) => entry.id === categoryId);
  if (!category) return;
  if (category.categoryType === 2) {
    pushToast("聚合分类不能直接放入项目", "error");
    return;
  }
  if (dragged.categoryId === categoryId) return;
  try {
    const detachesSource = dragged.sourceId !== null;
    await api.moveItem(itemId, categoryId, null);
    await Promise.all([refreshCategories(), loadItems(true)]);
    pushToast(
      detachesSource ? "已移动，并转为手动项目" : `已移动到「${category.name}」`,
      "info",
    );
  } catch (error) {
    pushToast(String(error), "error");
  }
}

async function dropItemOnItem(itemId: number, targetId: number, after = false) {
  const dragged = state.items.find((item) => item.id === itemId);
  const target = state.items.find((item) => item.id === targetId);
  if (!dragged || !target || itemId === targetId) return;
  // 同一程序在不同分类里的副本共用一个顺序，互相拖拽没有意义。
  if ((dragged.originItemId ?? dragged.id) === (target.originItemId ?? target.id)) return;
  if (!canModifyItem(dragged)) {
    pushToast("内置「已安装程序」项目不能移动", "error");
    return;
  }
  if (isInstalledItem(target)) {
    pushToast("内置「已安装程序」项目不能作为移动目标", "error");
    return;
  }
  // 其他排序方式会按自己的规则重新排列，写入的手动序号看不到效果。
  if (state.section === "recent") {
    pushToast("「最近使用」按时间排序，切到分类或所有工具再调整顺序", "info");
    return;
  }
  if (currentSort.value !== "default") {
    // 直接切到默认顺序再排，避免「拖了没反应」。
    await setSort("default");
    pushToast("已切换到「默认顺序」，可以手动调整位置了", "info");
  }
  // 收藏分组永远排在前面，跨分组拖拽会被排序规则推回原位。
  if (dragged.favorite !== target.favorite) {
    pushToast("收藏项目固定排在前面，取消收藏后再调整顺序", "info");
    return;
  }
  // 拖到另一个项目上只调整顺序，不改变分类；跨分类移动请拖到左侧分类上。
  try {
    await api.moveItem(
      itemId,
      dragged.categoryId,
      after ? null : target.id,
      after ? target.id : null,
    );
    await Promise.all([refreshCategories(), loadItems(true)]);
  } catch (error) {
    pushToast(String(error), "error");
  }
}

async function moveItemToCategory(item: Item, categoryId: number) {
  if (!canModifyItem(item)) {
    pushToast("内置「已安装程序」项目不能移动", "error");
    return;
  }
  if (isInstalledCategory(categoryId)) {
    pushToast("不能把项目移动到内置「已安装程序」分类", "error");
    return;
  }
  if (item.categoryId === categoryId) return;
  try {
    const detachesSource = item.sourceId !== null;
    await api.moveItem(item.id, categoryId, null);
    await Promise.all([refreshCategories(), loadItems(true)]);
    pushToast(detachesSource ? "已移动，并转为手动项目" : "已移动到分类", "info");
  } catch (error) {
    pushToast(String(error), "error");
  }
}

function itemAiContext(item: Item): AiItemContext {
  return {
    name: item.name,
    target: item.target,
    itemType: item.itemType,
    remark: item.remark,
    company: item.company,
    productName: item.productName,
    fileVersion: item.fileVersion,
    categoryId: item.categoryId,
    existingCategories: state.categories
      .filter((category) => category.id === item.categoryId)
      .map((category) => category.name),
    keywords: item.keywords,
    sourceKind: item.sourceId !== null ? "自动扫描来源" : "手动添加",
    openCount: item.openCount,
    favorite: item.favorite,
    needsRemark: !item.remark.trim(),
  };
}

function itemToInput(item: Item, overrides: Partial<ItemInput> = {}): ItemInput {
  return {
    categoryId: item.categoryId,
    itemType: item.itemType,
    name: item.name,
    target: item.target,
    args: item.args,
    startLocation: item.startLocation,
    runAsAdmin: item.runAsAdmin,
    icon: item.icon,
    htmlIcon: item.htmlIcon,
    remark: item.remark,
    relativePath: item.relativePath,
    fixedIcon: item.fixedIcon,
    aliases: item.aliases,
    ...overrides,
  };
}

async function aiClassifyItem(item: Item) {
  try {
    pushToast("AI 正在分析分类…", "info");
    const suggestion = await api.aiSuggestCategory(itemAiContext(item));
    if (suggestion.categoryId === -1 || suggestion.uncertain) {
      pushToast(suggestion.reason || "AI 无法确定合适的分类", "info");
      return;
    }
    if (suggestion.categoryId === item.categoryId) {
      pushToast(`AI 认为已在「${suggestion.categoryName}」：${suggestion.reason}`, "info");
      return;
    }
    const isNew = suggestion.categoryId === 0;
    const confidence =
      suggestion.confidence !== undefined
        ? `（置信度 ${Math.round(suggestion.confidence * 100)}%）`
        : "";
    showConfirm({
      title: isNew
        ? `AI 建议新建分类「${suggestion.categoryName}」`
        : `AI 建议复制到「${suggestion.categoryName}」${confidence}`,
      message: `${suggestion.reason}。${isNew ? "该分类目前不存在，确认后会先创建。" : ""}只会新增一份分类副本，原记录和磁盘文件都不会移动。`,
      confirmText: isNew ? "创建并复制" : "复制过去",
      danger: false,
      action: async () => {
        let categoryId = suggestion.categoryId;
        if (categoryId === 0) {
          const created = await api.createCategory({
            name: suggestion.categoryName,
            categoryType: 0,
          });
          categoryId = created.id;
          await refreshCategories();
        }
        await api.copyItemToCategory(item.id, categoryId);
        await Promise.all([refreshCategories(), loadItems(true)]);
        pushToast(`已复制到「${suggestion.categoryName}」`, "info");
      },
    });
  } catch (error) {
    pushToast(String(error), "error");
  }
}

async function aiGenerateRemarkForItem(item: Item) {
  if (!canModifyItem(item)) {
    pushToast("内置「已安装程序」项目不能生成备注", "error");
    return;
  }
  try {
    pushToast("AI 正在生成备注…", "info");
    const remark = await api.aiGenerateRemark(itemAiContext(item));
    await api.updateItem(item.id, itemToInput(item, { remark }));
    await Promise.all([refreshCategories(), loadItems(true)]);
    pushToast(`AI 备注：${remark}`, "info");
  } catch (error) {
    pushToast(String(error), "error");
  }
}

/** 打开「AI 一键备注」。categoryId 为空时按当前视图取范围。 */
function openAiRemark(categoryId?: number | null) {
  if (!state.settings.aiEnabled) {
    pushToast("请先在设置中启用 AI 功能", "error");
    state.settingsVisible = true;
    return;
  }
  if (state.aiClassifying) {
    pushToast("请先等待当前 AI 分类任务结束", "error");
    return;
  }
  if (state.aiRemarking) return;

  const explicit = categoryId !== undefined;
  const category = explicit
    ? state.categories.find((entry) => entry.id === categoryId) ?? null
    : currentCategory.value;
  if (!category && totalTools.value === 0) {
    pushToast("还没有可生成备注的工具", "error");
    return;
  }

  state.aiRemarkScope = {
    categoryId: category?.id ?? (explicit ? null : state.categoryId),
    categoryName: category?.name ?? "",
    favoritesOnly: !category && state.section === "favorites",
    recentOnly: !category && state.section === "recent",
  };
  state.aiRemarkVisible = true;
  state.aiRemarkSummary = null;
  state.aiRemarkError = "";
  state.aiRemarkProgress = null;
}

async function startAiRemark(mode: "incremental" | "full") {
  if (!state.settings.aiEnabled) {
    pushToast("请先在设置中启用 AI 功能", "error");
    state.settingsVisible = true;
    return;
  }
  if (state.aiRemarking) return;
  if (state.aiClassifying) {
    pushToast("请先等待当前 AI 分类任务结束", "error");
    return;
  }
  const scope = state.aiRemarkScope;
  state.aiRemarking = true;
  state.aiRemarkSummary = null;
  state.aiRemarkError = "";
  state.aiRemarkProgress = null;
  try {
    const summary = await api.aiRemarkRun({
      mode,
      categoryId: scope.categoryId ?? undefined,
      includeDescendants: true,
      favoritesOnly: scope.favoritesOnly || undefined,
      recentOnly: scope.recentOnly || undefined,
    });
    state.aiRemarkSummary = summary;
    await Promise.all([refreshCategories(), loadItems(true)]);
    if (summary.total === 0) {
      pushToast(summary.errors[0] ?? "当前范围内没有需要生成备注的工具", "info");
      return;
    }
    const parts = [
      `已生成 ${summary.generated} 个备注`,
      summary.updated > 0 ? `更新 ${summary.updated} 条记录` : "",
      summary.skipped > 0 ? `跳过 ${summary.skipped}` : "",
      summary.failed > 0 ? `失败 ${summary.failed}` : "",
    ].filter(Boolean);
    pushToast(parts.join("，"), summary.failed > 0 ? "error" : "info");
  } catch (error) {
    state.aiRemarkError = String(error);
    pushToast(`AI 备注失败：${String(error)}`, "error");
  } finally {
    state.aiRemarking = false;
  }
}

async function cancelAiRemark() {
  try {
    await api.aiClassifyCancel();
    pushToast("正在取消 AI 备注…", "info");
  } catch (error) {
    pushToast(String(error), "error");
  }
}

function closeAiRemark() {
  if (state.aiRemarking) return;
  state.aiRemarkVisible = false;
}

function onAiRemarkProgress(payload: AiRemarkProgress) {
  state.aiRemarkProgress = payload;
}

function aiClassifyAll() {
  void openAiClassify();
}

function openAiClassify(options: AiClassifyOptions = {}) {
  if (!state.settings.aiEnabled) {
    pushToast("请先在设置中启用 AI 功能", "error");
    state.settingsVisible = true;
    return;
  }
  if (state.aiClassifying) return;
  if (state.aiRemarking) {
    pushToast("请先等待当前 AI 备注任务结束", "error");
    return;
  }
  // 正在应用计划时重开对话框会把结果页冲掉，等应用结束再说。
  if (state.aiPlanApplying) {
    pushToast("正在应用分类，请稍候", "info");
    return;
  }
  if (totalTools.value === 0) {
    pushToast("还没有可分类的工具", "error");
    return;
  }
  state.aiPlanVisible = true;
  state.aiPlan = null;
  state.aiPlanResult = null;
  state.aiPlanError = "";
  state.aiPlanProgress = null;
  state.aiPlanLoading = false;
  state.aiStartOptions =
    Object.keys(options).length > 0
      ? { ...options }
      : { ...state.aiStartOptions };
}

async function startAiClassify(options: AiClassifyOptions = {}) {
  if (!state.settings.aiEnabled) {
    pushToast("请先在设置中启用 AI 功能", "error");
    state.settingsVisible = true;
    return;
  }
  if (state.aiClassifying || state.aiPlanLoading) return;
  if (totalTools.value === 0) {
    pushToast("还没有可分类的工具", "error");
    return;
  }
  state.aiPlanVisible = true;
  state.aiPlan = null;
  state.aiPlanResult = null;
  state.aiPlanError = "";
  state.aiPlanProgress = null;
  state.aiStartOptions = { ...options };
  state.aiPlanLoading = true;
  state.aiClassifying = true;
  state.aiClassifyDone = 0;
  state.aiClassifyTotal = 0;
  try {
    const plan = await api.aiClassifyPlan(options);
    state.aiPlan = plan;
    if (plan.items.length === 0) {
      state.aiPlanError =
        plan.errors[0] ?? "没有需要分类的工具；已分类的记录不会被重复处理";
    }
  } catch (error) {
    state.aiPlanError = String(error);
    pushToast(`AI 分类失败：${String(error)}`, "error");
  } finally {
    state.aiPlanLoading = false;
    state.aiClassifying = false;
    state.aiClassifyDone = 0;
    state.aiClassifyTotal = 0;
  }
}

async function applyAiPlan(decisions: AiDecision[]) {
  const plan = state.aiPlan;
  if (!plan || state.aiPlanApplying) return;
  if (decisions.length === 0) {
    pushToast("请至少选择一项要应用的分类", "error");
    return;
  }
  state.aiPlanApplying = true;
  try {
    const result = await api.aiClassifyApply(plan.runId, decisions);
    state.aiPlanResult = result;
    state.aiLastAppliedRunId = plan.runId;
    state.aiLastAppliedPlan = plan;
    await Promise.all([refreshCategories(), refreshSources(), loadItems(true)]);
    const parts = [
      `已应用 ${result.applied} 项`,
      result.skippedExisting > 0 ? `跳过已存在 ${result.skippedExisting}` : "",
      result.remarked > 0 ? `补充备注 ${result.remarked}` : "",
      result.createdCategories.length > 0
        ? `新建分类 ${result.createdCategories.length}`
        : "",
      result.failed > 0 ? `失败 ${result.failed}` : "",
    ].filter(Boolean);
    pushToast(parts.join("，"), result.failed > 0 ? "error" : "info");
  } catch (error) {
    pushToast(`应用分类失败：${String(error)}`, "error");
  } finally {
    state.aiPlanApplying = false;
  }
}

async function undoAiClassify(runId?: string) {
  const targetId = runId ?? state.aiLastAppliedRunId ?? state.aiPlan?.runId;
  if (!targetId) {
    pushToast("没有可撤销的 AI 分类", "error");
    return;
  }
  try {
    const result = await api.aiClassifyUndo(targetId);
    state.aiPlanResult = null;
    state.aiLastAppliedRunId = null;
    state.aiLastAppliedPlan = null;
    state.aiPlan = null;
    state.aiPlanVisible = false;
    await Promise.all([refreshCategories(), refreshSources(), loadItems(true)]);
    const parts = [
      result.applied > 0 ? `删除 ${result.applied} 条 AI 副本` : "",
      result.remarked > 0 ? `恢复 ${result.remarked} 条备注` : "",
      result.createdCategories.length > 0
        ? `清理 ${result.createdCategories.length} 个新建分类`
        : "",
    ].filter(Boolean);
    pushToast(parts.length > 0 ? `已撤销：${parts.join("，")}` : "已撤销", "info");
  } catch (error) {
    pushToast(`撤销失败：${String(error)}`, "error");
  }
}

async function cancelAiClassify() {
  try {
    await api.aiClassifyCancel();
    pushToast("正在取消 AI 分类…", "info");
  } catch (error) {
    pushToast(String(error), "error");
  }
}

function closeAiPlan() {
  if (state.aiPlanLoading || state.aiPlanApplying) return;
  state.aiPlanVisible = false;
}

function onAiClassifyProgress(payload: AiClassifyProgress) {
  state.aiPlanProgress = payload;
  state.aiClassifyDone = payload.done;
  state.aiClassifyTotal = payload.total;
}

function looksLikeFolder(path: string): boolean {
  const name = path.split(/[\\/]/).filter(Boolean).pop() ?? "";
  return !/\.[a-z0-9]{1,8}$/i.test(name);
}

async function addDroppedPaths(paths: string[]) {
  if (paths.length === 0) return;
  const selected = state.categories.find(
    (category) => category.id === state.categoryId && category.categoryType !== 2,
  );
  const categoryId =
    selected?.id ??
    state.categories.find((category) => category.name === "未分类" && category.categoryType !== 2)
      ?.id ??
    state.categories.find((category) => category.categoryType !== 2)?.id;
  if (!categoryId) {
    pushToast("请先创建一个分类，再拖入文件", "error");
    return;
  }
  try {
    for (const path of paths) {
      const name = baseName(path);
      await api.addItem({
        categoryId,
        itemType: looksLikeFolder(path) ? 1 : 0,
        name,
        target: path,
        remark: "拖入添加",
      });
    }
    await Promise.all([refreshCategories(), loadItems(true)]);
    pushToast(`已添加 ${paths.length} 个项目`, "info");
  } catch (error) {
    pushToast(String(error), "error");
  }
}

async function scanStartMenu() {
  try {
    const count = await api.scanStartMenu();
    await Promise.all([refreshCategories(), loadItems(true)]);
    pushToast(`开始菜单已导入 ${count} 个项目`, "info");
  } catch (error) {
    pushToast(String(error), "error");
  }
}

async function scanAppx() {
  try {
    const count = await api.scanAppx();
    await Promise.all([refreshCategories(), loadItems(true)]);
    pushToast(`已同步 ${count} 个已安装应用`, "info");
  } catch (error) {
    pushToast(String(error), "error");
  }
}

async function exportData() {
  try {
    const path = await api.exportData();
    if (path) pushToast(`已导出到 ${path}`, "info");
  } catch (error) {
    pushToast(String(error), "error");
  }
}

async function importData() {
  try {
    const result = await api.importData();
    if (!result) return;
    await Promise.all([refreshCategories(), refreshSources(), loadItems(true)]);
    pushToast(`已导入 ${result.categories} 个分类、${result.items} 个项目`, "info");
  } catch (error) {
    pushToast(String(error), "error");
  }
}

function showConfirm(options: {
  title: string;
  message: string;
  confirmText?: string;
  danger?: boolean;
  action: () => void | Promise<void>;
}) {
  state.confirm = {
    visible: true,
    title: options.title,
    message: options.message,
    confirmText: options.confirmText ?? "确认",
    danger: options.danger ?? true,
    action: options.action,
  };
}

function cancelConfirm() {
  state.confirm.visible = false;
  state.confirm.action = null;
}

async function resolveConfirm() {
  const action = state.confirm.action;
  state.confirm.visible = false;
  state.confirm.action = null;
  if (!action) return;
  try {
    await action();
  } catch (error) {
    pushToast(String(error), "error");
  }
}

function onScanStarted(payload: { sourceId: number }) {
  state.scanning[payload.sourceId] = 0;
}

function onScanProgress(payload: { sourceId: number; found: number }) {
  state.scanning[payload.sourceId] = payload.found;
}

function onScanFinished(payload: { sourceId: number }) {
  delete state.scanning[payload.sourceId];
  scheduleRefresh();
}

function onScanFailed(payload: { sourceId: number; message: string }) {
  delete state.scanning[payload.sourceId];
  pushToast(`扫描失败：${payload.message}`, "error");
  scheduleRefresh();
}

function onLibraryDirty(sourceId: number) {
  const existing = dirtyTimers.get(sourceId);
  if (existing) window.clearTimeout(existing);
  dirtyTimers.set(
    sourceId,
    window.setTimeout(() => {
      dirtyTimers.delete(sourceId);
      api.rescanSource(sourceId).catch(() => undefined);
    }, 1500),
  );
}

function onMaintenanceFinished(payload: MaintenanceState) {
  state.maintenance = payload;
  const parts: string[] = [];
  if (payload.cleanedInvalid > 0) parts.push(`清理 ${payload.cleanedInvalid} 个失效项目`);
  if (payload.itemsAdded > 0 || payload.itemsRemoved > 0 || payload.itemsUpdated > 0) {
    const changes: string[] = [];
    if (payload.itemsAdded > 0) changes.push(`新增 ${payload.itemsAdded}`);
    if (payload.itemsUpdated > 0) changes.push(`更新 ${payload.itemsUpdated}`);
    if (payload.itemsRemoved > 0) changes.push(`移除 ${payload.itemsRemoved}`);
    parts.push(`分类变动同步：${changes.join("、")} 项`);
  } else if (payload.syncedSources.length > 0) {
    parts.push("已安装程序和分类内容无变动");
  }
  if (!payload.updateCheckOk) {
    parts.push("分类内应用版本检测失败");
  } else if (payload.updatesAvailable > 0) {
    parts.push(`发现 ${payload.updatesAvailable} 个应用有新版可用`);
  }
  pushToast(`每日维护：${parts.join("，")}`, payload.lastError ? "error" : "info");
  // 维护可能新增 / 移除了项目、清理了失效项、回填了 latest_version，刷新对应视图。
  scheduleRefresh();
  refreshInvalidCount();
}

async function bindEvents() {
  const unlisteners = await Promise.all([
    api.onLibraryChanged(scheduleRefresh),
    api.onLibraryDirty(onLibraryDirty),
    api.onScanStarted(onScanStarted),
    api.onScanProgress(onScanProgress),
    api.onScanFinished(onScanFinished),
    api.onScanFailed(onScanFailed),
    api.onCategoryShortcut(activateCategory),
    api.onAiClassifyProgress(onAiClassifyProgress),
    api.onAiRemarkProgress(onAiRemarkProgress),
    api.onMaintenanceFinished(onMaintenanceFinished),
  ]);
  return () => unlisteners.forEach((unlisten) => unlisten());
}

export const currentCategory = computed(() =>
  state.categories.find((category) => category.id === state.categoryId) ?? null,
);
export const currentData = computed<CategoryData>(() =>
  currentCategory.value?.data ?? defaultCategoryData(),
);
export const currentView = computed<ViewMode>(() =>
  currentCategory.value ? currentCategory.value.data.itemLayout : state.view,
);
export const currentSort = computed(() =>
  currentCategory.value && state.section === "all"
    ? currentCategory.value.data.itemSort
    : state.section === "recent"
      ? "recent"
      : state.sort,
);
export const visibleItems = computed(() => {
  const showOnly = currentData.value.itemShowOnly;
  if (showOnly === "file") return state.items.filter((item) => item.itemType !== 1);
  if (showOnly === "folder") return state.items.filter((item) => item.itemType === 1);
  return state.items;
});
export const selectedCount = computed(() => state.selectedIds.length);
export const allVisibleSelected = computed(() => {
  const selectable = visibleItems.value.filter((item) => canModifyItem(item));
  return (
    selectable.length > 0 &&
    selectable.every((item) => state.selectedIds.includes(item.id))
  );
});
export const selectionUsesDedupe = computed(
  () => state.categoryId === null || currentCategory.value?.categoryType === 2,
);
export const totalSources = computed(() =>
  state.sources.filter((source) => !source.path.startsWith("registry://")).length,
);
export const totalTools = computed(() => state.totalToolCount);
export const scanningCount = computed(() => Object.keys(state.scanning).length);
export const scanningFound = computed(() =>
  Object.values(state.scanning).reduce((sum, found) => sum + found, 0),
);
export const activeSource = computed(() =>
  state.sources.find((source) => source.categoryId === state.categoryId) ?? null,
);
export const currentTitle = computed(() => {
  if (currentCategory.value) return currentCategory.value.name;
  if (state.section === "favorites") return "收藏";
  if (state.section === "recent") return "最近使用";
  return "所有工具";
});
export const currentSubtitle = computed(() => {
  if (currentCategory.value) {
    if (currentCategory.value.categoryType === 1) {
      return currentCategory.value.data.associateFolderPath ?? "关联文件夹分类";
    }
    if (currentCategory.value.categoryType === 2) return "聚合多个分类中的项目";
    if (currentCategory.value.categoryType === 3) {
      return "系统已安装的应用，含注册表程序和 Store 应用";
    }
    return "自定义分类";
  }
  if (state.section === "favorites") return "你标星过的项目，会一直留在这里";
  if (state.section === "recent") return "按最后一次启动时间排序";
  return "自动收集 · 本地运行";
});
export const scanningLabel = computed(() => {
  const ids = Object.keys(state.scanning).map(Number);
  if (ids.length === 0) return "";
  if (ids.length === 1) {
    const source = state.sources.find((item) => item.id === ids[0]);
    if (source?.path.startsWith("registry://")) return "正在扫描已安装程序";
    return source ? `正在扫描「${baseName(source.path)}」` : "正在扫描文件夹";
  }
  return `正在扫描 ${ids.length} 个来源`;
});

export const library = {
  state,
  refreshAll,
  refreshSources,
  refreshCategories,
  loadItems,
  loadSettings,
  saveSettings,
  selectSection,
  selectCategory,
  activateCategory,
  setKind,
  setSort,
  setView,
  setQuery,
  toggleCategoryExpanded,
  addSource,
  createFolderCategory,
  askRemoveSource,
  rescanSource,
  scanAll,
  openSourceFolder,
  openAddItem,
  openEditItem,
  isInstalledItem,
  isInstalledCategory,
  canModifyItem,
  closeItemDialog,
  saveItem,
  aiClassifyItem,
  aiGenerateRemarkForItem,
  aiClassifyAll,
  openAiClassify,
  startAiClassify,
  openAiRemark,
  startAiRemark,
  cancelAiRemark,
  closeAiRemark,
  resetNormalCategories,
  applyAiPlan,
  undoAiClassify,
  cancelAiClassify,
  closeAiPlan,
  askDeleteItem,
  toggleBatchMode,
  exitBatchMode,
  clearSelection,
  toggleItemSelection,
  toggleSelectAllVisible,
  openBatchMove,
  closeBatchMove,
  batchMoveItems,
  askBatchDelete,
  refreshInvalidCount,
  cleanupInvalidItems,
  refreshMaintenance,
  runMaintenanceNow,
  launchItem,
  revealItem,
  toggleFavorite,
  copyText,
  openContextMenu,
  showContextMenuAt,
  closeContextMenu,
  openCategoryMenu,
  closeCategoryMenu,
  openCategoryDialog,
  closeCategoryDialog,
  saveCategory,
  askDeleteCategory,
  updateCategoryData,
  updateCategoryDataById,
  toggleFixedCategory,
  moveCategory,
  canDropOnCategory,
  dropItemOnCategory,
  dropItemOnItem,
  moveItemToCategory,
  addDroppedPaths,
  scanStartMenu,
  scanAppx,
  exportData,
  importData,
  showConfirm,
  cancelConfirm,
  resolveConfirm,
  bindEvents,
};
