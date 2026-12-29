<script setup lang="ts">
import { computed, ref, watch } from "vue";
import type { AiDecision, AiPlanItem } from "@/api/types";
import { library, state } from "@/store/library";
import { pushToast } from "@/store/toast";
import Icon from "./Icon.vue";

interface PlanRow {
  item: AiPlanItem;
  accept: boolean;
  categoryId: number;
  categoryName: string;
  remark: string;
}

const rows = ref<PlanRow[]>([]);
const filter = ref<"actionable" | "review" | "all">("actionable");
const newNameError = ref("");

type CategoryStrategy = "existing" | "new" | "preset";
type SetupMode = "incremental" | "full";

interface PresetGroup {
  id: string;
  name: string;
  categories: string[];
}

const CATEGORY_PRESETS: PresetGroup[] = [
  {
    id: "general",
    name: "通用八类",
    categories: ["开发工具", "文件工具", "办公软件", "影音娱乐", "系统工具", "游戏", "设计创作", "通讯社交"],
  },
  {
    id: "office",
    name: "办公效率",
    categories: ["办公软件", "文件工具", "通讯社交", "系统工具", "影音娱乐"],
  },
  {
    id: "dev",
    name: "开发工具",
    categories: ["开发工具", "效率工具", "数据库工具", "设计创作", "文件工具", "系统工具"],
  },
  {
    id: "minimal",
    name: "轻量五类",
    categories: ["办公软件", "文件工具", "影音娱乐", "系统工具", "其他工具"],
  },
];

const PRESET_STORAGE_KEY = "launchdeck.aiPresetCategories.v2";
const LEGACY_PRESET_STORAGE_KEY = "launchdeck.aiPresetCategories.v1";
const PRESET_NAME_MAX = 12;
const PRESET_LIMIT = 64;

function presetNameKey(name: string) {
  return name.trim().replace(/\s+/g, " ").toLocaleLowerCase();
}

function normalizePresetList(names: unknown): string[] {
  if (!Array.isArray(names)) return [];
  const result: string[] = [];
  const seen = new Set<string>();
  for (const raw of names) {
    if (typeof raw !== "string") continue;
    const name = raw.trim().replace(/\s+/g, " ");
    if (!name || name === "未分类") continue;
    const key = presetNameKey(name);
    if (seen.has(key)) continue;
    seen.add(key);
    result.push(name);
    if (result.length >= PRESET_LIMIT) break;
  }
  return result;
}

function loadPresetCategories(): Record<string, string[]> {
  const defaults: Record<string, string[]> = {};
  for (const group of CATEGORY_PRESETS) defaults[group.id] = [...group.categories];
  try {
    const hasStorage = typeof localStorage !== "undefined";
    let raw = hasStorage ? localStorage.getItem(PRESET_STORAGE_KEY) : null;
    let legacy = false;
    if (!raw && hasStorage) {
      raw = localStorage.getItem(LEGACY_PRESET_STORAGE_KEY);
      legacy = Boolean(raw);
    }
    if (!raw) return defaults;
    const stored = JSON.parse(raw) as unknown;
    if (!stored || typeof stored !== "object") return defaults;
    for (const group of CATEGORY_PRESETS) {
      let names = normalizePresetList((stored as Record<string, unknown>)[group.id]);
      if (legacy) {
        // v1 默认预设里的「浏览器」已被移除；迁移用户自定义内容时一并换成常用分类。
        names = normalizePresetList(
          names.map((name) => (name === "浏览器" ? "文件工具" : name)),
        );
      }
      if (names.length) defaults[group.id] = names;
    }
    if (legacy && hasStorage) {
      localStorage.setItem(PRESET_STORAGE_KEY, JSON.stringify(defaults));
    }
  } catch {
    // 本地存储被禁用或内容损坏时，继续使用内置预设。
  }
  return defaults;
}

const presetCategories = ref<Record<string, string[]>>(loadPresetCategories());
const newPresetCategory = ref("");
const presetError = ref("");

function savePresetCategories() {
  try {
    localStorage.setItem(PRESET_STORAGE_KEY, JSON.stringify(presetCategories.value));
  } catch {
    // 忽略本地存储失败，当前会话仍然可用。
  }
}

const setup = ref({
  strategy: "existing" as CategoryStrategy,
  mode: "incremental" as SetupMode,
  includeInstalled: true,
  preset: "general",
});
const setupError = ref("");

const selectedPreset = computed(() => {
  const group =
    CATEGORY_PRESETS.find((preset) => preset.id === setup.value.preset) ??
    CATEGORY_PRESETS[0];
  return {
    ...group,
    categories: presetCategories.value[group.id] ?? [...group.categories],
  };
});

const presetIsCustom = computed(() => {
  const group =
    CATEGORY_PRESETS.find((preset) => preset.id === setup.value.preset) ??
    CATEGORY_PRESETS[0];
  const current = presetCategories.value[group.id] ?? group.categories;
  return (
    current.length !== group.categories.length ||
    current.some((name, index) => name !== group.categories[index])
  );
});

function presetCount(id: string) {
  return (
    presetCategories.value[id]?.length ??
    CATEGORY_PRESETS.find((group) => group.id === id)?.categories.length ??
    0
  );
}

function updatePresetCategory(index: number, event: Event) {
  const list = presetCategories.value[selectedPreset.value.id];
  if (!list) return;
  list[index] = (event.target as HTMLInputElement).value;
  presetError.value = "";
}

function normalizePresetCategory(index: number) {
  const group = selectedPreset.value;
  const list = presetCategories.value[group.id];
  if (!list) return;
  const name = (list[index] ?? "").trim().replace(/\s+/g, " ");
  if (!name) {
    list[index] = "";
    presetError.value = "分类名不能为空";
    return;
  }
  list[index] = name;
  presetError.value = list.some(
    (item, itemIndex) =>
      itemIndex !== index && presetNameKey(item) === presetNameKey(name),
  )
    ? "预设分类名不能重复"
    : "";
  savePresetCategories();
}

function addPresetCategory() {
  const name = newPresetCategory.value.trim().replace(/\s+/g, " ");
  if (!name) {
    presetError.value = "请输入要添加的分类名";
    return;
  }
  if (name.length > PRESET_NAME_MAX) {
    presetError.value = `单个分类名最多 ${PRESET_NAME_MAX} 个字`;
    return;
  }
  if (name === "未分类") {
    presetError.value = "「未分类」不能作为预设分类";
    return;
  }
  const list = presetCategories.value[selectedPreset.value.id];
  if (!list) return;
  if (list.length >= PRESET_LIMIT) {
    presetError.value = `最多 ${PRESET_LIMIT} 个预设分类`;
    return;
  }
  if (list.some((item) => presetNameKey(item) === presetNameKey(name))) {
    presetError.value = `已有「${name}」`;
    return;
  }
  list.push(name);
  newPresetCategory.value = "";
  presetError.value = "";
  savePresetCategories();
}

function removePresetCategory(index: number) {
  const list = presetCategories.value[selectedPreset.value.id];
  if (!list) return;
  if (list.length <= 1) {
    presetError.value = "至少保留一个预设分类";
    return;
  }
  list.splice(index, 1);
  presetError.value = "";
  savePresetCategories();
}

function resetSelectedPreset() {
  const group =
    CATEGORY_PRESETS.find((preset) => preset.id === setup.value.preset) ??
    CATEGORY_PRESETS[0];
  presetCategories.value[group.id] = [...group.categories];
  newPresetCategory.value = "";
  presetError.value = "";
  savePresetCategories();
}

function validatePresetCategories(): string[] | null {
  const group = selectedPreset.value;
  const list = presetCategories.value[group.id] ?? [];
  const names = list.map((name) => name.trim().replace(/\s+/g, " "));
  if (names.length === 0) {
    presetError.value = "至少保留一个预设分类";
    return null;
  }
  if (names.some((name) => !name)) {
    presetError.value = "分类名不能为空";
    return null;
  }
  if (names.some((name) => name.length > PRESET_NAME_MAX)) {
    presetError.value = `单个分类名最多 ${PRESET_NAME_MAX} 个字`;
    return null;
  }
  if (names.some((name) => name === "未分类")) {
    presetError.value = "「未分类」不能作为预设分类";
    return null;
  }
  const keys = new Set(names.map(presetNameKey));
  if (keys.size !== names.length) {
    presetError.value = "预设分类名不能重复";
    return null;
  }
  presetCategories.value[group.id] = names;
  savePresetCategories();
  return names;
}

const normalCategoryCount = computed(
  () =>
    state.categories.filter(
      (category) =>
        category.categoryType === 0 && category.name.trim() !== "未分类",
    ).length,
);

watch(
  () => setup.value.preset,
  () => {
    newPresetCategory.value = "";
    presetError.value = "";
  },
);

const plan = computed(() => state.aiPlan);
const result = computed(() => state.aiPlanResult);
const visible = computed(() => state.aiPlanVisible);
const loading = computed(() => state.aiPlanLoading);
const applying = computed(() => state.aiPlanApplying);
const progress = computed(() => state.aiPlanProgress);
const planErrors = computed(() =>
  (plan.value?.errors ?? []).filter(
    (error) => !error.startsWith("已取消："),
  ),
);

/** 批次错误往往会重复同一句话：折成「同类错误 ×N」并截断，避免整屏都是 id 列表。 */
const planErrorLines = computed(() => {
  const groups = new Map<string, number>();
  for (const raw of planErrors.value) {
    const key = raw
      .replace(/id=\d+\s*[：:]\s*/g, "")
      .replace(/第\s*\d+\s*批[：:]\s*/g, "")
      .slice(0, 120);
    groups.set(key, (groups.get(key) ?? 0) + 1);
  }
  return Array.from(groups.entries())
    .sort((left, right) => right[1] - left[1])
    .slice(0, 4)
    .map(([text, count]) =>
      count > 1 ? `${text}（${count} 次）` : text,
    );
});

const normalCategories = computed(() =>
  state.categories.filter(
    (category) => category.categoryType === 0 && category.name.trim() !== "未分类",
  ),
);

function resetSetup() {
  const options = state.aiStartOptions;
  const presetNames = options.presetCategoryNames ?? [];
  const preset = options.presetGroup
    ? CATEGORY_PRESETS.find((entry) => entry.id === options.presetGroup)
    : CATEGORY_PRESETS.find((entry) =>
        entry.categories.length === presetNames.length &&
        entry.categories.every((name) => presetNames.includes(name)),
      );
  const strategy: CategoryStrategy = presetNames.length
    ? "preset"
    : options.allowNewCategories === true
      ? "new"
      : options.allowNewCategories === false
        ? "existing"
        : state.settings.aiAllowNewCategories
          ? "new"
          : "existing";
  setup.value = {
    strategy:
      strategy === "existing" && normalCategoryCount.value === 0
        ? "new"
        : strategy,
    mode: options.mode === "full" ? "full" : "incremental",
    includeInstalled:
      options.includeInstalled ?? state.settings.aiIncludeInstalled,
    preset: preset?.id ?? "general",
  };
  newPresetCategory.value = "";
  presetError.value = "";
  setupError.value = "";
}

watch(
  () => [visible.value, state.aiStartOptions] as const,
  () => {
    if (visible.value && !plan.value && !loading.value) resetSetup();
  },
  { immediate: true, deep: true },
);

watch(
  plan,
  (value) => {
    newNameError.value = "";
    if (!value) {
      rows.value = [];
      return;
    }
    rows.value = value.items.map((item) => ({
      item,
      accept:
        item.categoryId !== -1 &&
        item.status !== "existing" &&
        item.status !== "skipped_unknown" &&
        item.status !== "failed" &&
        (item.status === "suggested" ||
          (item.status === "review" && !state.settings.aiReviewBeforeApply)),
      categoryId: item.categoryId,
      categoryName: item.categoryName,
      remark: item.remark,
    }));
  },
  { immediate: true },
);

const actionableCount = computed(
  () =>
    rows.value.filter(
      (row) =>
        row.item.status === "suggested" || row.item.status === "review",
    ).length,
);
const reviewCount = computed(
  () => rows.value.filter((row) => row.item.status === "review").length,
);
const existingCount = computed(
  () => rows.value.filter((row) => row.item.status === "existing").length,
);
const skippedCount = computed(
  () =>
    rows.value.filter(
      (row) =>
        row.item.status === "skipped_unknown" || row.item.status === "failed",
    ).length,
);
const acceptedCount = computed(
  () => rows.value.filter((row) => row.accept && row.categoryId !== -1).length,
);

const filteredRows = computed(() => {
  if (filter.value === "review") {
    return rows.value.filter((row) => row.item.status === "review");
  }
  if (filter.value === "actionable") {
    return rows.value.filter(
      (row) =>
        row.item.status === "suggested" ||
        row.item.status === "review" ||
        row.item.status === "failed",
    );
  }
  return rows.value;
});

function statusLabel(status: AiPlanItem["status"]) {
  switch (status) {
    case "suggested":
      return "建议";
    case "review":
      return "待复核";
    case "existing":
      return "已存在";
    case "skipped_unknown":
      return "不确定";
    case "failed":
      return "失败";
    case "applied":
      return "已应用";
    default:
      return status;
  }
}

function originLabel(origin: AiPlanItem["origin"]) {
  if (origin === "rule") return "规则";
  if (origin === "cache") return "缓存";
  return "AI";
}

function confidenceText(value: number) {
  if (!value) return "";
  return `${Math.round(value * 100)}%`;
}

function setRowAccept(row: PlanRow, value: boolean) {
  row.accept = value && row.categoryId !== -1;
}

function onCheck(row: PlanRow, event: Event) {
  setRowAccept(row, (event.target as HTMLInputElement).checked);
}

function onCategoryChange(row: PlanRow) {
  const wasNewCategory = row.item.isNewCategory;
  row.item.isNewCategory = row.categoryId === 0;
  if (row.categoryId === -1) {
    row.accept = false;
    return;
  }
  if (row.categoryId === 0 && !wasNewCategory) {
    row.categoryName = "";
  }
  if (row.categoryId > 0) {
    const category = normalCategories.value.find(
      (entry) => entry.id === row.categoryId,
    );
    row.categoryName = category?.name ?? row.categoryName;
  }
  row.item.categoryId = row.categoryId;
  row.item.categoryName = row.categoryName;
  row.item.status = "suggested";
  row.accept = true;
}

function selectHighConfidence() {
  const threshold = state.settings.aiConfidenceThreshold;
  rows.value.forEach((row) => {
    if (
      (row.item.status === "suggested" || row.item.status === "review") &&
      row.item.categoryId !== -1 &&
      row.item.confidence >= threshold
    ) {
      row.accept = true;
    }
  });
}

function selectAllSuggested() {
  rows.value.forEach((row) => {
    if (
      (row.item.status === "suggested" || row.item.status === "review") &&
      row.item.categoryId !== -1
    ) {
      row.accept = true;
    }
  });
}

function clearSelection() {
  rows.value.forEach((row) => {
    row.accept = false;
  });
}

function categoryNameLength(name: string) {
  return Array.from(name).length;
}

const RESERVED_AI_NAMES = ["所有工具", "收藏", "最近使用", "已安装程序", "未分类"];

function validateNewCategoryName(name: string) {
  if (!name) return "新建分类需要填写分类名";
  const length = categoryNameLength(name);
  if (length < 2 || length > PRESET_NAME_MAX) {
    return `分类名需要 2-${PRESET_NAME_MAX} 个字，当前 ${length} 个`;
  }
  if (RESERVED_AI_NAMES.some((reserved) => presetNameKey(reserved) === presetNameKey(name))) {
    return `「${name}」是内置分类名，不能作为新建分类`;
  }
  return "";
}

async function apply() {
  newNameError.value = "";
  // 应用前先统一清洗新建分类名：长度/保留名校验、同名合并到已有分类。
  // 先整体校验、再统一改写，避免校验到一半失败时已经改掉部分行的选择。
  const mergeTargets: Array<{
    row: PlanRow;
    categoryId: number;
    categoryName: string;
  }> = [];
  const canonicalNewNames = new Map<string, string>();
  for (const row of rows.value) {
    if (!row.accept || row.categoryId !== 0) continue;
    const name = row.categoryName.trim().replace(/\s+/g, " ");
    const error = validateNewCategoryName(name);
    if (error) {
      newNameError.value = `「${row.item.name}」：${error}`;
      return;
    }
    const key = presetNameKey(name);
    const existing = state.categories.find(
      (category) =>
        category.categoryType === 0 &&
        category.name !== "未分类" &&
        presetNameKey(category.name) === key,
    );
    if (existing) {
      mergeTargets.push({
        row,
        categoryId: existing.id,
        categoryName: existing.name,
      });
      continue;
    }
    const conflicting = state.categories.find(
      (category) => category.categoryType !== 0 && presetNameKey(category.name) === key,
    );
    if (conflicting) {
      newNameError.value = `「${name}」与现有分类重名（不是普通分类），请换一个名字`;
      return;
    }
    // 多条记录写同一个新分类名时，统一成第一次出现的写法，便于后端归并。
    if (!canonicalNewNames.has(key)) canonicalNewNames.set(key, name);
  }

  for (const target of mergeTargets) {
    target.row.categoryId = target.categoryId;
    target.row.categoryName = target.categoryName;
    target.row.item.categoryId = target.categoryId;
    target.row.item.categoryName = target.categoryName;
    target.row.item.isNewCategory = false;
    target.row.item.status = "suggested";
  }
  for (const row of rows.value) {
    if (!row.accept || row.categoryId !== 0) continue;
    row.categoryName =
      canonicalNewNames.get(presetNameKey(row.categoryName)) ?? row.categoryName;
  }
  if (mergeTargets.length > 0) {
    pushToast(`已有同名分类，已并入 ${mergeTargets.length} 项`, "info");
  }

  const decisions = rows.value
    .filter((row) => row.accept && row.categoryId !== -1)
    .map<AiDecision>((row) => ({
      itemId: row.item.itemId,
      categoryId: row.categoryId,
      categoryName:
        row.categoryId === 0
          ? row.categoryName.trim()
          : normalCategories.value.find((entry) => entry.id === row.categoryId)
              ?.name ?? row.categoryName,
      remark: row.remark.trim(),
      accept: true,
    }));
  await library.applyAiPlan(decisions);
}

async function cancel() {
  await library.cancelAiClassify();
}

async function start() {
  setupError.value = "";
  presetError.value = "";
  if (setup.value.strategy === "existing" && normalCategoryCount.value === 0) {
    setupError.value = "当前没有普通分类，请选择「允许 AI 新建分类」或「使用预设分类」。";
    return;
  }
  let presetNames: string[] = [];
  if (setup.value.strategy === "preset") {
    const validated = validatePresetCategories();
    if (!validated) {
      setupError.value = presetError.value;
      return;
    }
    presetNames = validated;
  }
  await library.startAiClassify({
    mode: setup.value.mode,
    includeInstalled: setup.value.includeInstalled,
    allowNewCategories: setup.value.strategy !== "existing",
    maxNewCategories:
      setup.value.strategy === "preset"
        ? presetNames.length
        : setup.value.strategy === "new"
          ? state.settings.aiMaxNewCategories > 0
            ? state.settings.aiMaxNewCategories
            : 8
          : 0,
    confidenceThreshold: state.settings.aiConfidenceThreshold,
    presetCategoryNames: presetNames,
    presetGroup:
      setup.value.strategy === "preset" ? setup.value.preset : undefined,
    privacyMode: state.settings.aiPrivacyMode,
  });
}

function resetCategories() {
  library.resetNormalCategories(() => {
    if (setup.value.strategy === "existing") setup.value.strategy = "new";
    setup.value.mode = "full";
  });
}

function backToSetup() {
  library.openAiClassify({ ...state.aiStartOptions });
}

async function retryFailed() {
  if (!plan.value) return;
  await library.startAiClassify({
    ...state.aiStartOptions,
    mode: "retry",
    retryRunId: plan.value.runId,
  });
}

async function resumeClassification() {
  // 继续被取消的计划必须回到增量模式；不能把上一次「全量重评」留下的
  // force 标记一起带过来，否则会把全量重跑当成续跑。
  await library.startAiClassify({
    ...state.aiStartOptions,
    mode: "incremental",
    force: false,
    retryRunId: undefined,
    itemIds: undefined,
  });
}

async function fullReclassify() {
  // 清掉 retry 相关参数：后端看到 retryRunId 会只重跑上次的失败项，
  // 「全量重评」就名存实亡了。
  await library.startAiClassify({
    ...state.aiStartOptions,
    mode: "full",
    force: true,
    retryRunId: undefined,
    itemIds: undefined,
  });
}

async function undo() {
  await library.undoAiClassify(plan.value?.runId);
}

function close() {
  if (loading.value || applying.value) return;
  library.closeAiPlan();
}
</script>

<template>
  <Teleport to="body">
    <div v-if="visible" class="backdrop" @mousedown.self="close">
      <div class="panel">
        <header class="header">
          <div class="title">
            <span class="title-icon"><Icon name="spark" :size="18" /></span>
            <div>
              <h2>AI 分类计划</h2>
              <p v-if="plan">
                共 {{ plan.total }} 条 · 规则 {{ plan.stats.rule }} · 缓存
                {{ plan.stats.cache }} · AI {{ plan.stats.ai }} · 调用
                {{ plan.stats.calls }} 次
              </p>
              <p v-else>先生成一份可预览、可修改、可撤销的分类计划。</p>
            </div>
          </div>
          <button class="icon-button" type="button" :disabled="loading || applying" @click="close">
            ×
          </button>
        </header>

        <div v-if="result" class="result">
          <div class="result-icon">✓</div>
          <h3>已应用 {{ result.applied }} 项</h3>
          <p>
            跳过已存在 {{ result.skippedExisting }} · 补充备注 {{ result.remarked }} ·
            新建分类 {{ result.createdCategories.length }} · 失败 {{ result.failed }}
          </p>
          <div v-if="result.errors.length" class="errors">
            <span v-for="error in result.errors.slice(0, 4)" :key="error">{{ error }}</span>
          </div>
          <div class="result-actions">
            <button class="ghost" type="button" @click="undo">撤销本次应用</button>
            <button class="primary" type="button" @click="close">完成</button>
          </div>
        </div>

        <div v-else-if="loading" class="loading">
          <div class="spinner" />
          <h3>正在生成分类计划</h3>
          <p v-if="progress">
            已处理 {{ progress.done }} / {{ progress.total }} · 规则
            {{ progress.rule ?? 0 }} · 缓存 {{ progress.cache ?? 0 }} · AI
            {{ progress.ai ?? 0 }} · 失败 {{ progress.failed ?? 0 }}
          </p>
          <p v-else>正在读取工具库和分类样例…</p>
          <button class="ghost" type="button" @click="cancel">取消分类</button>
        </div>

        <div v-else-if="state.aiPlanError && !plan" class="empty">
          <h3>没有生成计划</h3>
          <p>{{ state.aiPlanError }}</p>
          <div class="result-actions">
            <button class="ghost" type="button" @click="backToSetup">返回选项</button>
            <button class="ghost" type="button" @click="fullReclassify">全量重评</button>
            <button class="primary" type="button" @click="close">关闭</button>
          </div>
        </div>

        <div v-else-if="!plan" class="setup">
          <div class="setup-intro">
            <h3>先选择怎么分类</h3>
            <p>不会立即调用模型；生成计划后仍可逐项修改、筛选，再决定应用。</p>
          </div>

          <section class="setup-section cleanup-section">
            <div>
              <h4>重新测试前清理</h4>
              <p class="setup-hint">
                当前有 {{ normalCategoryCount }} 个普通分类。清理会把项目移到「未分类」，保留文件夹和「已安装程序」分类。
              </p>
            </div>
            <button
              class="ghost danger"
              type="button"
              :disabled="normalCategoryCount === 0"
              @click="resetCategories"
            >
              清空普通分类
            </button>
          </section>

          <section class="setup-section">
            <h4>分类方式</h4>
            <div class="strategy-grid">
              <label
                class="strategy-card"
                :class="{ active: setup.strategy === 'existing' }"
              >
                <input v-model="setup.strategy" type="radio" value="existing" />
                <strong>只归入现有分类</strong>
                <span>只使用已有分类，不新建；没有合适分类时转人工处理。</span>
              </label>
              <label
                class="strategy-card"
                :class="{ active: setup.strategy === 'new' }"
              >
                <input v-model="setup.strategy" type="radio" value="new" />
                <strong>允许 AI 新建分类</strong>
                <span>现有分类不合适时，由 AI 自行归纳新分类。</span>
              </label>
              <label
                class="strategy-card"
                :class="{ active: setup.strategy === 'preset' }"
              >
                <input v-model="setup.strategy" type="radio" value="preset" />
                <strong>使用预设分类</strong>
                <span>从一组固定分类里选择，缺少的分类会在应用时创建。</span>
              </label>
            </div>
          </section>

          <section v-if="setup.strategy === 'preset'" class="setup-section">
            <div class="preset-head">
              <h4>预设分类组</h4>
              <button
                v-if="presetIsCustom"
                class="link-button"
                type="button"
                @click="resetSelectedPreset"
              >
                恢复默认
              </button>
            </div>
            <select v-model="setup.preset" class="setup-select">
              <option v-for="preset in CATEGORY_PRESETS" :key="preset.id" :value="preset.id">
                {{ preset.name }} · {{ presetCount(preset.id) }} 个分类
              </option>
            </select>
            <div class="preset-edit-grid">
              <div
                v-for="(name, index) in selectedPreset.categories"
                :key="index"
                class="preset-edit-item"
              >
                <input
                  class="preset-edit-input"
                  :value="name"
                  maxlength="12"
                  placeholder="分类名"
                  @input="updatePresetCategory(index, $event)"
                  @blur="normalizePresetCategory(index)"
                />
                <button
                  class="preset-remove"
                  type="button"
                  :disabled="selectedPreset.categories.length <= 1"
                  title="移除这个预设分类"
                  @click="removePresetCategory(index)"
                >
                  ×
                </button>
              </div>
            </div>
            <div class="preset-add-row">
              <input
                v-model="newPresetCategory"
                class="preset-add-input"
                maxlength="12"
                placeholder="添加分类名，例如：虚拟机"
                @keydown.enter.prevent="addPresetCategory"
              />
              <button class="ghost" type="button" @click="addPresetCategory">
                添加
              </button>
            </div>
            <p v-if="presetError" class="error-text">{{ presetError }}</p>
            <p class="setup-hint">
              可直接修改上面的分类名，也可添加或删除；修改会保存在本机。应用时会复用同名分类，没有的才创建。
            </p>
          </section>

          <section class="setup-section">
            <h4>处理范围</h4>
            <div class="range-row">
              <label :class="{ active: setup.mode === 'incremental' }">
                <input v-model="setup.mode" type="radio" value="incremental" />
                增量处理
                <span>跳过已由 AI 分类且置信度足够的项</span>
              </label>
              <label :class="{ active: setup.mode === 'full' }">
                <input v-model="setup.mode" type="radio" value="full" />
                全量重评
                <span>忽略跳过条件，所有候选都重新判断</span>
              </label>
            </div>
            <label class="check-row">
              <input v-model="setup.includeInstalled" type="checkbox" />
              包含「已安装程序」里的应用（只读，分类结果会复制到普通分类）
            </label>
          </section>

          <footer class="setup-footer">
            <span v-if="setupError" class="error-text">{{ setupError }}</span>
            <div class="footer-actions">
              <button class="ghost" type="button" @click="close">取消</button>
              <button class="primary" type="button" @click="start">
                生成分类计划
              </button>
            </div>
          </footer>
        </div>

        <template v-else>
          <div v-if="plan.items.length === 0" class="empty">
            <h3>{{ plan.cancelled ? "已取消分类" : "不需要分类" }}</h3>
            <p v-if="plan.cancelled">
              未完成的工具没有加入本次计划，可以继续运行；已生成的结果会重新利用缓存。
            </p>
            <p v-else>{{ plan.errors[0] ?? "所有工具都已处理过，没有新的候选。" }}</p>
            <div class="result-actions">
              <button
                class="ghost"
                type="button"
                @click="plan.cancelled ? resumeClassification() : fullReclassify()"
              >
                {{ plan.cancelled ? "继续分类" : "全量重评" }}
              </button>
              <button class="primary" type="button" @click="close">关闭</button>
            </div>
          </div>

          <template v-else>
            <div class="summary">
              <div class="stat">
                <strong>{{ actionableCount }}</strong>
                <span>可应用</span>
              </div>
              <div class="stat warn">
                <strong>{{ reviewCount }}</strong>
                <span>待复核</span>
              </div>
              <div class="stat">
                <strong>{{ existingCount }}</strong>
                <span>已存在</span>
              </div>
              <div class="stat">
                <strong>{{ skippedCount }}</strong>
                <span>未确定/失败</span>
              </div>
              <div class="stat">
                <strong>{{ plan.newCategories.length }}</strong>
                <span>新分类</span>
              </div>
            </div>

            <div v-if="plan.newCategories.length" class="new-categories">
              <span class="new-label">本次将新建</span>
              <span
                v-for="category in plan.newCategories"
                :key="category.name"
                class="new-chip"
              >
                <img
                  v-if="category.icon?.startsWith('data:')"
                  :src="category.icon"
                  alt=""
                />
                <span v-else class="new-chip-emoji">{{ category.icon }}</span>
                {{ category.name }}
                <em>{{ category.count }}</em>
              </span>
            </div>

            <div v-if="plan.cancelled" class="notice">
              <span>已取消：已完成的结果保留在下方，未完成的工具没有加入计划。</span>
              <button class="link-button" type="button" @click="resumeClassification">
                继续分类
              </button>
            </div>

            <div v-if="planErrorLines.length" class="errors">
              <span v-for="error in planErrorLines" :key="error">{{ error }}</span>
            </div>

            <div class="toolbar">
              <div class="filters">
                <button
                  type="button"
                  :class="{ active: filter === 'actionable' }"
                  @click="filter = 'actionable'"
                >
                  可应用
                </button>
                <button
                  type="button"
                  :class="{ active: filter === 'review' }"
                  @click="filter = 'review'"
                >
                  待复核
                </button>
                <button
                  type="button"
                  :class="{ active: filter === 'all' }"
                  @click="filter = 'all'"
                >
                  全部
                </button>
              </div>
              <div class="bulk">
                <button type="button" @click="selectHighConfidence">只选高置信度</button>
                <button type="button" @click="selectAllSuggested">全选建议</button>
                <button type="button" @click="clearSelection">全不选</button>
                <button type="button" @click="fullReclassify">全量重评</button>
              </div>
            </div>

            <div class="rows">
              <div
                v-for="row in filteredRows"
                :key="row.item.itemId"
                class="row"
                :class="[row.item.status, { muted: !row.accept }]"
              >
                <label class="check">
                  <input
                    type="checkbox"
                    :checked="row.accept"
                    :disabled="row.item.categoryId === -1 || row.item.status === 'existing'"
                    @change="onCheck(row, $event)"
                  />
                </label>
                <div class="item-info">
                  <strong>{{ row.item.name }}</strong>
                  <span>{{ row.item.target }}</span>
                  <div class="badges">
                    <span class="badge">{{ statusLabel(row.item.status) }}</span>
                    <span class="badge origin">{{ originLabel(row.item.origin) }}</span>
                    <span v-if="row.item.isNewCategory" class="badge new">新分类</span>
                    <span v-if="row.item.confidence" class="badge">
                      {{ confidenceText(row.item.confidence) }}
                    </span>
                    <span v-if="row.item.productFamily" class="badge family">
                      {{ row.item.productFamily }}
                    </span>
                  </div>
                </div>
                <div class="decision">
                  <select v-model.number="row.categoryId" @change="onCategoryChange(row)">
                    <option v-if="row.item.categoryId === -1" :value="-1">
                      不确定 / 暂不分类
                    </option>
                    <option :value="0">新建分类</option>
                    <option
                      v-for="category in normalCategories"
                      :key="category.id"
                      :value="category.id"
                    >
                      {{ category.name }}
                    </option>
                  </select>
                  <input
                    v-if="row.categoryId === 0"
                    v-model="row.categoryName"
                    class="new-name"
                    type="text"
                    maxlength="12"
                    placeholder="2-12 个字的分类名"
                  />
                  <input
                    v-if="row.item.needsRemark || row.remark"
                    v-model="row.remark"
                    class="remark"
                    type="text"
                    maxlength="20"
                    placeholder="可选：补一句备注"
                  />
                </div>
                <div class="reason">
                  {{ row.item.reason }}
                  <span v-if="row.item.alternatives.length" class="alternatives">
                    备选：{{ row.item.alternatives.join(" / ") }}
                  </span>
                </div>
              </div>
              <p v-if="filteredRows.length === 0" class="empty-list">这个筛选下没有项目。</p>
            </div>

            <footer class="footer">
              <div class="footer-info">
                已选 <strong>{{ acceptedCount }}</strong> 项
                <span v-if="newNameError" class="error-text">{{ newNameError }}</span>
              </div>
              <div class="footer-actions">
                <button v-if="plan.items.some((item) => item.status === 'failed')" class="ghost" type="button" @click="retryFailed">
                  重试失败项
                </button>
                <button class="ghost" type="button" @click="close">稍后再说</button>
                <button
                  class="primary"
                  type="button"
                  :disabled="applying || acceptedCount === 0"
                  @click="apply"
                >
                  {{ applying ? "正在应用…" : `应用 ${acceptedCount} 项` }}
                </button>
              </div>
            </footer>
          </template>
        </template>
      </div>
    </div>
  </Teleport>
</template>

<style scoped>
.backdrop {
  position: fixed;
  inset: 0;
  z-index: 120;
  display: grid;
  place-items: center;
  padding: 24px;
  background: rgba(4, 8, 16, 0.72);
  backdrop-filter: blur(10px);
}

.panel {
  width: min(920px, 96vw);
  max-height: 86vh;
  display: flex;
  flex-direction: column;
  overflow: hidden;
  border: 1px solid var(--border);
  border-radius: 18px;
  background: var(--panel);
  box-shadow: 0 24px 80px rgba(0, 0, 0, 0.45);
}

.header {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 16px;
  padding: 18px 20px 14px;
  border-bottom: 1px solid var(--border);
}

.title {
  display: flex;
  gap: 11px;
}

.title-icon {
  display: grid;
  place-items: center;
  width: 36px;
  height: 36px;
  border-radius: 10px;
  background: var(--accent-soft);
  color: var(--accent);
  flex-shrink: 0;
}

h2 {
  margin: 0;
  font-size: 17px;
}

.title p {
  margin: 3px 0 0;
  color: var(--text-dim);
  font-size: 13.5px;
}

.icon-button {
  width: 28px;
  height: 28px;
  border-radius: 8px;
  background: var(--surface);
  color: var(--text-muted);
  font-size: 18px;
  line-height: 1;
}

.icon-button:hover {
  background: var(--surface-hover);
  color: var(--text);
}

.icon-button:disabled {
  background: transparent;
  color: var(--text-muted);
  cursor: not-allowed;
}

.setup {
  flex: 1;
  min-height: 0;
  overflow: auto;
  padding: 18px 20px;
}

.setup-intro h3 {
  margin: 0 0 4px;
  font-size: 15px;
}

.setup-intro p {
  margin: 0;
  color: var(--text-muted);
  font-size: 13.5px;
  line-height: 1.5;
}

.setup-section {
  margin-top: 14px;
  padding: 12px;
  border: 1px solid var(--border);
  border-radius: 12px;
  background: var(--surface);
}

.setup-section h4 {
  margin: 0 0 9px;
  color: var(--text);
  font-size: 14.5px;
}

.strategy-grid {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 8px;
}

.strategy-card {
  display: grid;
  gap: 5px;
  align-content: start;
  padding: 10px;
  border: 1px solid var(--border);
  border-radius: 10px;
  background: rgba(255, 255, 255, 0.025);
  cursor: pointer;
}

.strategy-card:hover {
  border-color: var(--border-strong);
  background: var(--surface-hover);
}

.strategy-card.active {
  border-color: var(--accent);
  background: var(--accent-soft);
}

.strategy-card input {
  justify-self: start;
  margin: 0;
  accent-color: var(--accent);
}

.strategy-card strong {
  color: var(--text);
  font-size: 14.5px;
}

.strategy-card span {
  color: var(--text-muted);
  font-size: 13px;
  line-height: 1.45;
}

.setup-select {
  width: 100%;
  padding: 7px 9px;
  border: 1px solid var(--border);
  border-radius: 8px;
  background: var(--bg-elevated);
  color: var(--text);
  font-size: 14.5px;
}

.preset-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
}

.preset-head h4 {
  margin: 0;
}

.preset-edit-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 6px;
  max-height: 180px;
  overflow-y: auto;
  margin-top: 9px;
  padding-right: 2px;
}

.preset-edit-item {
  display: flex;
  align-items: center;
  gap: 3px;
  min-width: 0;
  padding: 0 4px 0 7px;
  border: 1px solid var(--border);
  border-radius: 8px;
  background: var(--bg-elevated);
}

.preset-edit-input {
  flex: 1;
  min-width: 0;
  border: 0;
  background: transparent;
  color: var(--text);
  padding: 5px 0;
  font: inherit;
  font-size: 13.5px;
}

.preset-edit-input:focus {
  outline: none;
}

.preset-edit-item:focus-within {
  border-color: var(--accent-line);
}

.preset-remove {
  width: 20px;
  height: 20px;
  border: 0;
  border-radius: 5px;
  background: transparent;
  color: var(--text-muted);
  font-size: 15px;
  line-height: 1;
  cursor: pointer;
}

.preset-remove:hover {
  background: rgba(248, 113, 113, 0.1);
  color: #fca5a5;
}

.preset-remove:disabled {
  opacity: 0.35;
  cursor: not-allowed;
}

.preset-add-row {
  display: flex;
  gap: 6px;
  margin-top: 7px;
}

.preset-add-input {
  flex: 1;
  min-width: 0;
  padding: 6px 8px;
  border: 1px solid var(--border);
  border-radius: 8px;
  background: var(--bg-elevated);
  color: var(--text);
  font: inherit;
  font-size: 13.5px;
}

.preset-add-input::placeholder {
  color: var(--text-dim);
}

.preset-add-row .ghost {
  flex-shrink: 0;
  padding: 5px 10px;
  font-size: 13.5px;
}

.setup-hint {
  margin: 8px 0 0;
  color: var(--text-muted);
  font-size: 13px;
  line-height: 1.5;
}

.range-row {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 8px;
}

.range-row label {
  display: grid;
  grid-template-columns: auto 1fr;
  gap: 7px;
  align-items: start;
  padding: 9px 10px;
  border: 1px solid var(--border);
  border-radius: 9px;
  color: var(--text);
  font-size: 14.5px;
  cursor: pointer;
}

.range-row label span {
  grid-column: 2;
  color: var(--text-muted);
  font-size: 13px;
  line-height: 1.4;
}

.range-row label.active {
  border-color: var(--accent);
  background: var(--accent-soft);
}

.range-row input {
  margin: 1px 0 0;
  accent-color: var(--accent);
}

.check-row {
  display: flex;
  gap: 7px;
  align-items: flex-start;
  margin-top: 10px;
  color: var(--text-muted);
  font-size: 13.5px;
  line-height: 1.45;
  cursor: pointer;
}

.check-row input {
  margin: 1px 0 0;
  accent-color: var(--accent);
}

.cleanup-section {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
}

.cleanup-section h4 {
  margin-bottom: 3px;
}

.cleanup-section .setup-hint {
  margin: 0;
}

.ghost.danger {
  border-color: rgba(248, 113, 113, 0.35);
  color: #fca5a5;
  flex-shrink: 0;
}

.ghost.danger:hover {
  border-color: rgba(248, 113, 113, 0.6);
  background: rgba(248, 113, 113, 0.1);
  color: #fecaca;
}

.setup-footer {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  margin-top: 16px;
}

@media (max-width: 720px) {
  .strategy-grid {
    grid-template-columns: 1fr;
  }

  .range-row {
    grid-template-columns: 1fr;
  }

  .preset-edit-grid {
    grid-template-columns: 1fr;
    max-height: 220px;
  }

  .cleanup-section {
    align-items: flex-start;
    flex-direction: column;
  }

  .setup-footer {
    align-items: stretch;
    flex-direction: column;
  }
}

.summary {
  display: grid;
  grid-template-columns: repeat(5, minmax(0, 1fr));
  gap: 8px;
  padding: 12px 20px;
}

.stat {
  padding: 9px 11px;
  border: 1px solid var(--border);
  border-radius: 10px;
  background: var(--surface);
}

.stat strong {
  display: block;
  font-size: 18px;
  color: var(--text);
}

.stat span {
  color: var(--text-dim);
  font-size: 13px;
}

.stat.warn strong {
  color: #fbbf24;
}

.new-categories {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 7px;
  padding: 0 20px 12px;
}

.new-label {
  color: var(--text-dim);
  font-size: 13.5px;
}

.new-chip {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 5px 9px;
  border: 1px dashed var(--accent);
  border-radius: 999px;
  color: var(--accent);
  font-size: 13.5px;
}

.new-chip img {
  width: 14px;
  height: 14px;
  object-fit: contain;
}

.new-chip-emoji {
  font-size: 14.5px;
  line-height: 1;
}

.new-chip em {
  margin-left: 2px;
  color: var(--text-dim);
  font-style: normal;
}

.errors {
  display: grid;
  gap: 4px;
  margin: 0 20px 10px;
  padding: 8px 10px;
  border: 1px solid rgba(248, 113, 113, 0.3);
  border-radius: 9px;
  background: rgba(248, 113, 113, 0.08);
  color: #fca5a5;
  font-size: 13px;
}

.notice {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  margin: 0 20px 10px;
  padding: 8px 10px;
  border: 1px solid rgba(251, 191, 36, 0.28);
  border-radius: 9px;
  background: rgba(251, 191, 36, 0.08);
  color: #fde68a;
  font-size: 13.5px;
}

.link-button {
  flex-shrink: 0;
  padding: 2px 4px;
  border: 0;
  background: transparent;
  color: var(--accent);
  font-size: 13.5px;
  font-weight: 650;
}

.link-button:hover {
  text-decoration: underline;
}

.toolbar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  padding: 10px 20px;
  border-top: 1px solid var(--border);
  border-bottom: 1px solid var(--border);
  background: var(--surface);
}

.filters,
.bulk {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
}

.filters button,
.bulk button {
  padding: 5px 9px;
  border: 1px solid var(--border);
  border-radius: 8px;
  background: var(--surface);
  color: var(--text-muted);
  font-size: 14.5px;
  font-weight: 500;
}

.filters button:hover,
.bulk button:hover {
  border-color: var(--border-strong);
  background: var(--surface-hover);
  color: var(--text);
}

.filters button.active {
  border-color: var(--accent);
  background: var(--accent-soft);
  color: var(--accent);
}

.rows {
  flex: 1;
  min-height: 160px;
  overflow: auto;
  padding: 6px 14px;
}

.row {
  display: grid;
  grid-template-columns: 26px minmax(150px, 1.2fr) minmax(160px, 0.9fr) minmax(160px, 1fr);
  gap: 10px;
  align-items: center;
  padding: 9px 8px;
  border-bottom: 1px solid var(--border);
}

.row.muted {
  opacity: 0.9;
}

.row.existing,
.row.skipped_unknown {
  opacity: 0.88;
}

.row.failed {
  opacity: 0.9;
}

.check input {
  width: 15px;
  height: 15px;
}

.item-info {
  min-width: 0;
}

.item-info strong {
  display: block;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-size: 14.5px;
}

.item-info > span {
  display: block;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  color: var(--text-muted);
  font-size: 13px;
}

.badges {
  display: flex;
  flex-wrap: wrap;
  gap: 4px;
  margin-top: 4px;
}

.badge {
  padding: 2px 5px;
  border-radius: 5px;
  background: var(--surface);
  color: var(--text-muted);
  font-size: 13px;
}

.badge.origin {
  color: #93c5fd;
}

.badge.new {
  color: var(--accent);
}

.badge.family {
  max-width: 120px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  color: #c4b5fd;
}

.decision {
  display: grid;
  gap: 4px;
}

.decision select,
.decision input {
  width: 100%;
  padding: 5px 7px;
  border: 1px solid var(--border);
  border-radius: 7px;
  background: var(--surface);
  color: var(--text);
  font-size: 13.5px;
}

.new-name,
.remark {
  font-size: 13px !important;
}

.reason {
  color: var(--text-muted);
  font-size: 13px;
  line-height: 1.45;
}

.alternatives {
  display: block;
  margin-top: 3px;
  color: #93c5fd;
}

.empty-list {
  padding: 22px;
  text-align: center;
  color: var(--text-dim);
  font-size: 13.5px;
}

.footer {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  padding: 12px 20px;
  border-top: 1px solid var(--border);
  background: var(--surface);
}

.footer-info {
  color: var(--text-dim);
  font-size: 13.5px;
}

.footer-info strong {
  color: var(--accent);
}

.error-text {
  margin-left: 8px;
  color: #fca5a5;
}

.footer-actions,
.result-actions {
  display: flex;
  gap: 8px;
}

.primary,
.ghost {
  padding: 8px 14px;
  border-radius: 9px;
  font-size: 14.5px;
}

.primary {
  border: 1px solid var(--accent);
  background: var(--accent);
  color: #06121a;
  font-weight: 650;
}

.primary:disabled {
  border-color: rgba(94, 234, 212, 0.35);
  background: rgba(94, 234, 212, 0.28);
  color: #c7fff6;
  opacity: 1;
  cursor: not-allowed;
}

.ghost {
  border: 1px solid var(--border);
  background: var(--surface);
  color: var(--text-muted);
}

.ghost:hover {
  border-color: var(--border-strong);
  background: var(--surface-hover);
  color: var(--text);
}

.ghost:disabled {
  color: var(--text-muted);
  opacity: 0.85;
  cursor: not-allowed;
}

.loading,
.empty,
.result {
  display: grid;
  place-items: center;
  gap: 10px;
  padding: 56px 24px;
  text-align: center;
}

.loading h3,
.empty h3,
.result h3 {
  margin: 0;
  font-size: 15px;
}

.loading p,
.empty p,
.result p {
  margin: 0;
  color: var(--text-dim);
  font-size: 13.5px;
}

.spinner {
  width: 28px;
  height: 28px;
  border: 2px solid var(--border);
  border-top-color: var(--accent);
  border-radius: 50%;
  animation: spin 0.8s linear infinite;
}

@keyframes spin {
  to {
    transform: rotate(360deg);
  }
}

.result-icon {
  display: grid;
  place-items: center;
  width: 44px;
  height: 44px;
  border-radius: 50%;
  background: var(--accent-soft);
  color: var(--accent);
  font-size: 22px;
}

@media (max-width: 720px) {
  .summary {
    grid-template-columns: repeat(3, minmax(0, 1fr));
  }

  .row {
    grid-template-columns: 24px 1fr;
  }

  .decision,
  .reason {
    grid-column: 2;
  }
}
</style>
