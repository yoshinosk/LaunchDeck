<script setup lang="ts">
import { computed, ref, watch } from "vue";
import type { AppSettings, DuplicateGroup } from "@/api/types";
import { api } from "@/api";
import { library, state } from "@/store/library";
import { pushToast } from "@/store/toast";
import Icon from "./Icon.vue";
import ShortcutInput from "./ShortcutInput.vue";

const visible = computed(() => state.settingsVisible);
const draft = ref<AppSettings>({ ...state.settings });
const saving = ref(false);
const duplicateGroups = ref<DuplicateGroup[]>([]);
const duplicateChecked = ref(false);
const findingDuplicates = ref(false);
const aiTesting = ref(false);
const aiModelsLoading = ref(false);
const availableModels = ref<string[]>([]);
const aiProvider = ref("custom");
const isLegacyOpenCode = computed(() =>
  draft.value.aiBaseUrl.toLowerCase().includes("opencode.ai/zen/"),
);

const aiProviders = [
  {
    id: "commandcode",
    name: "CommandCode",
    baseUrl: "https://api.commandcode.ai/provider/v1",
    defaultModel: "deepseek/deepseek-v4-flash",
  },
  {
    id: "opencode-go",
    name: "OpenCode Go（订阅）",
    baseUrl: "https://opencode.ai/inference/go/openai/v1",
    defaultModel: "deepseek-v4-flash",
  },
  {
    id: "opencode-zen",
    name: "OpenCode Zen（按量）",
    baseUrl: "https://opencode.ai/inference/openai/v1",
    defaultModel: "glm-5.3",
  },
  {
    id: "openrouter",
    name: "OpenRouter",
    baseUrl: "https://openrouter.ai/api/v1",
    defaultModel: "openrouter/auto",
  },
  {
    id: "deepseek",
    name: "DeepSeek",
    baseUrl: "https://api.deepseek.com/v1",
    defaultModel: "deepseek-chat",
  },
  {
    id: "kimi",
    name: "Kimi（Moonshot）",
    baseUrl: "https://api.moonshot.cn/v1",
    defaultModel: "kimi-k3",
  },
  {
    id: "minimax",
    name: "MiniMax",
    baseUrl: "https://api.minimax.cn/v1",
    defaultModel: "MiniMax-M3",
  },
  {
    id: "mimo",
    name: "小米 MiMo",
    baseUrl: "https://api.xiaomimimo.com/v1",
    defaultModel: "mimo-v2.5-pro",
  },
  { id: "custom", name: "自定义", baseUrl: "", defaultModel: "" },
] as const;

function providerForUrl(url: string): string {
  const normalized = url.trim().replace(/\/+$/, "").toLowerCase();
  const match = aiProviders.find(
    (provider) =>
      provider.id !== "custom" && provider.baseUrl.toLowerCase() === normalized,
  );
  if (match) return match.id;
  if (normalized.includes("opencode.ai")) {
    if (
      normalized.includes("/inference/go") ||
      normalized.includes("/zen/go/")
    ) {
      return "opencode-go";
    }
    if (normalized.includes("/inference") || normalized.includes("/zen/v1")) {
      return "opencode-zen";
    }
  }
  return "custom";
}

function syncProviderFromUrl() {
  const match = providerForUrl(draft.value.aiBaseUrl);
  if (match !== aiProvider.value) aiProvider.value = match;
}

function applyProvider() {
  const provider = aiProviders.find((entry) => entry.id === aiProvider.value);
  if (!provider || provider.id === "custom") {
    availableModels.value = [];
    return;
  }
  draft.value.aiBaseUrl = provider.baseUrl;
  draft.value.aiModel = provider.defaultModel;
  availableModels.value = [];
  if (draft.value.aiApiKey.trim()) void fetchModels();
}

watch(
  () => state.settingsVisible,
  (open) => {
    if (open) {
      draft.value = { ...state.settings };
      duplicateGroups.value = [];
      duplicateChecked.value = false;
      availableModels.value = [];
      aiProvider.value = providerForUrl(draft.value.aiBaseUrl);
      void library.refreshInvalidCount();
      void library.refreshMaintenance();
    }
  },
);

const maintenance = computed(() => state.maintenance);
const maintenanceUpdates = computed(() => maintenance.value?.updates ?? []);
const maintenanceSyncSources = computed(() => maintenance.value?.syncedSources ?? []);
const maintenanceTime = computed(() => {
  const timestamp = maintenance.value?.lastRunAt ?? 0;
  if (!timestamp) return "尚未执行";
  const date = new Date(timestamp);
  const pad = (value: number) => String(value).padStart(2, "0");
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())} ${pad(date.getHours())}:${pad(date.getMinutes())}`;
});

async function runMaintenance() {
  await library.runMaintenanceNow();
  void library.refreshInvalidCount();
}

const themes = [
  { id: "dark", label: "深空", swatch: "#080a0e", accent: "#5eead4" },
  { id: "midnight", label: "午夜蓝", swatch: "#070b18", accent: "#8b9cff" },
  { id: "light", label: "浅色", swatch: "#eef2f8", accent: "#0f766e" },
] as const;

const accents = ["#5eead4", "#22d3ee", "#8b9cff", "#fbbf24", "#fb7185", "#a3e635"];

async function chooseBackground() {
  const image = await api.pickBackground();
  if (image) draft.value.backgroundImage = image;
}

function close() {
  state.settingsVisible = false;
}

async function save() {
  saving.value = true;
  try {
    await library.saveSettings({ ...draft.value });
    close();
  } finally {
    saving.value = false;
  }
}

async function run(action: "start" | "appx" | "export" | "import" | "cleanup") {
  if (action === "start") await library.scanStartMenu();
  else if (action === "appx") await library.scanAppx();
  else if (action === "export") await library.exportData();
  else if (action === "cleanup") library.cleanupInvalidItems();
  else await library.importData();
}

async function findDuplicates() {
  if (findingDuplicates.value) return;
  findingDuplicates.value = true;
  try {
    duplicateGroups.value = await api.findDuplicates();
    duplicateChecked.value = true;
    if (duplicateGroups.value.length === 0) {
      pushToast("没有发现重复项目", "info");
    }
  } catch (error) {
    pushToast(`查找重复项目失败：${String(error)}`, "error");
  } finally {
    findingDuplicates.value = false;
  }
}

async function fetchModels() {
  if (!draft.value.aiBaseUrl.trim()) {
    pushToast("请先填写 AI 接口地址", "error");
    return;
  }
  if (!draft.value.aiApiKey.trim() && aiProvider.value !== "custom") {
    pushToast("请先填写 API Key，再获取模型列表", "error");
    return;
  }
  if (aiModelsLoading.value) return;
  aiModelsLoading.value = true;
  try {
    const models = await api.aiListModels({
      baseUrl: draft.value.aiBaseUrl,
      apiKey: draft.value.aiApiKey,
      model: draft.value.aiModel,
      timeoutSecs: draft.value.aiTimeoutSecs,
    });
    availableModels.value = models;
    if (!draft.value.aiModel.trim() && models[0]) draft.value.aiModel = models[0];
    pushToast(`已获取 ${models.length} 个模型，可下拉选择或直接输入`, "info");
  } catch (error) {
    availableModels.value = [];
    pushToast(`获取模型失败：${String(error)}`, "error");
  } finally {
    aiModelsLoading.value = false;
  }
}

async function testAi() {
  if (!draft.value.aiBaseUrl.trim() || !draft.value.aiModel.trim()) {
    pushToast("请先填写 AI 接口地址和模型", "error");
    return;
  }
  aiTesting.value = true;
  try {
    const reply = await api.aiTestConnection({
      baseUrl: draft.value.aiBaseUrl,
      apiKey: draft.value.aiApiKey,
      model: draft.value.aiModel,
      timeoutSecs: draft.value.aiTimeoutSecs,
    });
    pushToast(`连接成功，模型回复：${reply.slice(0, 48)}`, "info");
  } catch (error) {
    pushToast(`连接失败：${String(error)}`, "error");
  } finally {
    aiTesting.value = false;
  }
}

function openAiPlan() {
  close();
  void library.openAiClassify({
    mode: draft.value.aiClassifyMode === "full" ? "full" : "incremental",
    includeInstalled: draft.value.aiIncludeInstalled,
    allowNewCategories: draft.value.aiAllowNewCategories,
    maxNewCategories: draft.value.aiMaxNewCategories,
    confidenceThreshold: draft.value.aiConfidenceThreshold,
    privacyMode: draft.value.aiPrivacyMode,
  });
}

async function undoAi() {
  close();
  await library.undoAiClassify();
}

function removeDuplicates(group: DuplicateGroup) {
  const ids = group.items.filter((item) => item.id !== group.keepId).map((item) => item.id);
  if (ids.length === 0) return;
  library.showConfirm({
    title: `移除「${group.label}」的重复记录`,
    message: `将保留推荐的一条，移除其余 ${ids.length} 条记录。只从工具库删除，不会动磁盘文件；自动扫描的项目下次扫描时可能再次出现。`,
    confirmText: "移除",
    action: async () => {
      await api.deleteItems(ids, false);
      await library.refreshAll();
      await library.refreshInvalidCount();
      await findDuplicates();
      pushToast(`已移除 ${ids.length} 条重复记录`, "info");
    },
  });
}
</script>

<template>
  <Teleport to="body">
    <div v-if="visible" class="dialog-backdrop" @mousedown.self="close">
      <section class="settings-dialog" @click.stop>
        <header class="dialog-head">
          <div>
            <h2>设置</h2>
            <p>外观、窗口行为、快速搜索、AI 和数据管理都在这里。</p>
          </div>
          <button class="close-btn" type="button" @click="close">
            <Icon name="close" :size="16" />
          </button>
        </header>

        <div class="dialog-body">
          <section class="setting-section">
            <div class="section-head">
              <span class="section-icon"><Icon name="spark" :size="15" /></span>
              <div>
                <h3>外观</h3>
                <p>主题、强调色、背景图和整体圆角。</p>
              </div>
            </div>

            <div class="theme-row">
              <button
                v-for="theme in themes"
                :key="theme.id"
                type="button"
                class="theme-card"
                :class="{ on: draft.theme === theme.id }"
                @click="draft.theme = theme.id"
              >
                <span class="theme-swatch" :style="{ background: theme.swatch }">
                  <i :style="{ background: theme.accent }" />
                </span>
                <span>{{ theme.label }}</span>
              </button>
            </div>

            <div class="field-row">
              <label class="field">
                <span>强调色</span>
                <div class="accent-row">
                  <button
                    v-for="color in accents"
                    :key="color"
                    type="button"
                    class="accent-dot"
                    :class="{ on: draft.accent === color }"
                    :style="{ background: color }"
                    @click="draft.accent = color"
                  />
                  <input v-model="draft.accent" type="color" />
                </div>
              </label>
              <label class="field">
                <span>背景图片</span>
                <div class="path-input">
                  <input
                    :value="draft.backgroundImage ? '已选择背景图片' : '没有背景图片'"
                    type="text"
                    readonly
                  />
                  <button type="button" @click="chooseBackground">选择</button>
                  <button v-if="draft.backgroundImage" type="button" @click="draft.backgroundImage = null">
                    清除
                  </button>
                </div>
              </label>
            </div>

            <label class="field">
              <span>背景不透明度 {{ Math.round(draft.backgroundOpacity * 100) }}%</span>
              <input
                v-model.number="draft.backgroundOpacity"
                class="range"
                type="range"
                min="0"
                max="0.8"
                step="0.02"
              />
            </label>

            <div class="switch-grid">
              <label class="switch"><input v-model="draft.rounded" type="checkbox" /> 圆角界面</label>
              <label class="switch"><input v-model="draft.fontShadow" type="checkbox" /> 文字阴影</label>
              <label class="switch"><input v-model="draft.hideItemName" type="checkbox" /> 隐藏项目名称</label>
              <label class="switch"><input v-model="draft.showItemPath" type="checkbox" /> 悬停显示路径</label>
              <label class="switch"><input v-model="draft.doubleClickOpen" type="checkbox" /> 双击启动</label>
              <label class="switch"><input v-model="draft.openAfterLaunch" type="checkbox" /> 启动后隐藏主界面</label>
            </div>
          </section>

          <section class="setting-section">
            <div class="section-head">
              <span class="section-icon"><Icon name="sliders" :size="15" /></span>
              <div>
                <h3>窗口与系统</h3>
                <p>托盘、开机启动和窗口行为。</p>
              </div>
            </div>

            <div class="switch-grid">
              <label class="switch"><input v-model="draft.startup" type="checkbox" /> 开机启动（静默进托盘）</label>
              <label class="switch"><input v-model="draft.closeToTray" type="checkbox" /> 关闭时最小化到托盘</label>
              <label class="switch"><input v-model="draft.alwaysTop" type="checkbox" /> 窗口始终置顶</label>
              <label class="switch"><input v-model="draft.hideOnBlur" type="checkbox" /> 失去焦点时隐藏</label>
              <label class="switch"><input v-model="draft.lockSize" type="checkbox" /> 锁定窗口大小</label>
              <label class="switch"><input v-model="draft.skipTaskbar" type="checkbox" /> 不在任务栏显示</label>
            </div>

            <div class="field-row">
              <label class="field">
                <span>默认图标大小 {{ draft.iconSize }} px</span>
                <input v-model.number="draft.iconSize" class="range" type="range" min="36" max="90" step="2" />
              </label>
              <label class="field">
                <span>网格列数（0 为自动）</span>
                <input v-model.number="draft.gridColumns" type="number" min="0" max="10" />
              </label>
            </div>
          </section>

          <section class="setting-section">
            <div class="section-head">
              <span class="section-icon"><Icon name="search" :size="15" /></span>
              <div>
                <h3>快速搜索</h3>
                <p>独立搜索窗口，按快捷键呼出。</p>
              </div>
            </div>

            <div class="switch-grid">
              <label class="switch"><input v-model="draft.quickSearchEnabled" type="checkbox" /> 启用快速搜索</label>
              <label class="switch"><input v-model="draft.recordOpenCount" type="checkbox" /> 记录启动次数</label>
              <label class="switch"><input v-model="draft.checkInvalid" type="checkbox" /> 失效项目置灰</label>
            </div>

            <div class="field-row">
              <label class="field">
                <span>快速搜索快捷键</span>
                <ShortcutInput v-model="draft.quickSearchShortcut" placeholder="Ctrl+Alt+Space" />
              </label>
              <label class="field">
                <span>主窗口显示/隐藏快捷键</span>
                <ShortcutInput v-model="draft.mainShortcut" placeholder="留空可关闭" />
              </label>
            </div>
            <p class="hint">点击输入框后直接按下组合键即可录制（支持 Alt+Space 等系统组合键）；Esc 取消，Backspace / Delete 清空。保存后生效，若组合键被其他软件占用，保存时会提示注册失败。</p>
          </section>

          <section class="setting-section">
            <div class="section-head">
              <span class="section-icon"><Icon name="refresh" :size="15" /></span>
              <div>
                <h3>自动维护</h3>
                <p>每天清理失效项目、同步已安装程序与关联文件夹的变动，并检测分类内应用是否有可用更新。</p>
              </div>
            </div>

            <div class="switch-grid">
              <label class="switch">
                <input v-model="draft.autoMaintenance" type="checkbox" />
                每日自动清理、同步分类并检测更新
              </label>
            </div>

            <div class="maintenance-panel">
              <div class="maintenance-line">
                <span>上次维护：{{ maintenanceTime }}</span>
                <span v-if="maintenance?.lastRunAt">
                  清理 {{ maintenance.cleanedInvalid }} 个失效项 ·
                  分类新增 {{ maintenance.itemsAdded }} / 更新 {{ maintenance.itemsUpdated }} / 移除 {{ maintenance.itemsRemoved }} ·
                  {{ maintenance.updateCheckOk ? `${maintenance.updatesAvailable} 个应用有新版` : "版本检测失败" }}
                </span>
              </div>
              <p v-if="maintenance?.lastRunAt && maintenance.lastError" class="maintenance-error">
                {{ maintenance.lastError }}
              </p>
              <div class="data-actions maintenance-actions">
                <button
                  type="button"
                  :disabled="state.maintenanceRunning"
                  @click="runMaintenance"
                >
                  <Icon name="refresh" :size="15" />
                  {{ state.maintenanceRunning ? "正在维护…" : "立即维护" }}
                </button>
              </div>
              <div v-if="maintenanceSyncSources.length > 0" class="update-list">
                <div class="update-head">分类内容变动同步</div>
                <ul>
                  <li
                    v-for="source in maintenanceSyncSources"
                    :key="source.sourceId"
                    :title="source.path"
                  >
                    <span class="update-name">{{ source.name }}</span>
                    <span v-if="source.error" class="update-version">同步失败：{{ source.error }}</span>
                    <span v-else-if="source.skipped" class="update-version">正在扫描，本次跳过</span>
                    <span v-else-if="source.added || source.updated || source.removed" class="update-version">
                      新增 {{ source.added }} · 更新 {{ source.updated }} · 移除 {{ source.removed }}（共 {{ source.total }} 项）
                    </span>
                    <span v-else class="update-version">无变动（共 {{ source.total }} 项）</span>
                  </li>
                </ul>
              </div>
              <div v-if="maintenanceUpdates.length > 0" class="update-list">
                <div class="update-head">
                  发现 {{ maintenanceUpdates.length }} 个应用有可用更新
                </div>
                <ul>
                  <li
                    v-for="update in maintenanceUpdates"
                    :key="update.target"
                    :title="`${update.wingetId}\n${update.target}`"
                  >
                    <span class="update-name">{{ update.name }}</span>
                    <span class="update-version">
                      {{ update.currentVersion || "未知版本" }} → {{ update.latestVersion }}
                    </span>
                  </li>
                </ul>
              </div>
              <p v-else-if="maintenance?.lastRunAt && maintenance.updateCheckOk" class="hint">
                分类内的应用均为最新版本。
              </p>
            </div>
            <p class="hint">
              维护任务每天最多自动执行一次，也可以在任意时间点「立即维护」。同步会重新扫描「已安装程序」（新装的应用会补进来、卸载的会移除）和关联文件夹（文件新增、变化或删除会更新到对应分类）；版本检测依赖系统的 winget（应用安装程序），只提示有可用新版本的应用，不会自动升级它们；清理失效项只处理手动添加且目标路径已不存在的项目。
            </p>
          </section>

          <section class="setting-section">
            <div class="section-head">
              <span class="section-icon"><Icon name="spark" :size="15" /></span>
              <div>
                <h3>AI</h3>
                <p>OpenAI 兼容的 Chat Completions 接口，用于智能分类和生成备注。</p>
              </div>
            </div>

            <div class="switch-grid">
              <label class="switch">
                <input v-model="draft.aiEnabled" type="checkbox" />
                启用 AI 功能
              </label>
            </div>

            <div class="field-row">
              <label class="field">
                <span>服务商</span>
                <select v-model="aiProvider" @change="applyProvider">
                  <option v-for="provider in aiProviders" :key="provider.id" :value="provider.id">
                    {{ provider.name }}
                  </option>
                </select>
              </label>
              <label class="field">
                <span>API 地址</span>
                <input
                  v-model="draft.aiBaseUrl"
                  type="text"
                  spellcheck="false"
                  placeholder="例如 https://api.deepseek.com/v1"
                  @input="syncProviderFromUrl"
                />
              </label>
            </div>

            <p v-if="aiProvider.startsWith('opencode')" class="ai-provider-hint">
              OpenCode Go 与 Zen 的 Base URL 不同：订阅 Go 选 Go，按量付费选 Zen；Key 不能跨套餐使用。
            </p>
            <p v-if="isLegacyOpenCode" class="ai-provider-hint warn">
              检测到旧版 OpenCode 地址，请按套餐重新选择 OpenCode Go 或 OpenCode Zen。
            </p>

            <div class="field-row">
              <label class="field">
                <span>模型</span>
                <div class="path-input">
                  <input
                    v-model="draft.aiModel"
                    type="text"
                    list="ai-model-options"
                    spellcheck="false"
                    placeholder="选择或输入模型名"
                  />
                  <datalist id="ai-model-options">
                    <option v-for="model in availableModels" :key="model" :value="model" />
                  </datalist>
                  <button type="button" :disabled="aiModelsLoading" @click="fetchModels">
                    {{ aiModelsLoading ? "获取中…" : "获取模型" }}
                  </button>
                </div>
              </label>
              <label class="field">
                <span>API Key</span>
                <input
                  v-model="draft.aiApiKey"
                  type="password"
                  spellcheck="false"
                  autocomplete="off"
                  placeholder="填写服务商提供的 Key"
                />
              </label>
            </div>

            <div class="field-row">
              <label class="field">
                <span>超时（秒）</span>
                <input v-model.number="draft.aiTimeoutSecs" type="number" min="10" max="180" />
              </label>
              <div class="field">
                <span>连接测试</span>
                <button class="ai-test-button" type="button" :disabled="aiTesting" @click="testAi">
                  <Icon name="spark" :size="14" />
                  {{ aiTesting ? "正在测试…" : "测试连接" }}
                </button>
              </div>
            </div>

            <div class="section-head sub-head">
              <span class="section-icon"><Icon name="grid" :size="15" /></span>
              <div>
                <h3>AI 分类策略</h3>
                <p>默认增量运行；分类和备注可分别指定模型，留空沿用上面的模型。</p>
              </div>
            </div>

            <div class="field-row">
              <label class="field">
                <span>分类模型</span>
                <input
                  v-model="draft.aiClassifyModel"
                  type="text"
                  list="ai-model-options"
                  spellcheck="false"
                  placeholder="留空使用默认模型"
                />
              </label>
              <label class="field">
                <span>备注模型</span>
                <input
                  v-model="draft.aiRemarkModel"
                  type="text"
                  list="ai-model-options"
                  spellcheck="false"
                  placeholder="留空使用默认模型"
                />
              </label>
            </div>

            <div class="field-row">
              <label class="field">
                <span>运行模式</span>
                <select v-model="draft.aiClassifyMode">
                  <option value="incremental">增量（推荐）</option>
                  <option value="full">全量重新评估</option>
                </select>
              </label>
              <label class="field">
                <span>路径隐私</span>
                <select v-model="draft.aiPrivacyMode">
                  <option value="full">完整路径</option>
                  <option value="redacted">仅末两级</option>
                  <option value="name">仅文件名</option>
                </select>
              </label>
            </div>

            <div class="field-row">
              <label class="field">
                <span>低置信度阈值</span>
                <input
                  v-model.number="draft.aiConfidenceThreshold"
                  type="number"
                  min="0"
                  max="1"
                  step="0.05"
                />
              </label>
              <label class="field">
                <span>单次最多新建分类</span>
                <input
                  v-model.number="draft.aiMaxNewCategories"
                  type="number"
                  min="0"
                  max="64"
                />
              </label>
            </div>

            <div class="switch-grid">
              <label class="switch">
                <input v-model="draft.aiAllowNewCategories" type="checkbox" />
                允许 AI 新建分类
              </label>
              <label class="switch">
                <input v-model="draft.aiRuleFirst" type="checkbox" />
                先走本地规则
              </label>
              <label class="switch">
                <input v-model="draft.aiCacheEnabled" type="checkbox" />
                复用分类缓存
              </label>
              <label class="switch">
                <input v-model="draft.aiIncludeInstalled" type="checkbox" />
                增量模式包含已安装程序
              </label>
              <label class="switch">
                <input v-model="draft.aiReviewBeforeApply" type="checkbox" />
                低置信度必须人工复核
              </label>
            </div>
            <p class="hint">
              增量模式会跳过已 AI 分类且置信度足够的程序；全量模式会重新评估全部程序。新分类会先在预览里汇总，超过上限的部分会转为待复核。
            </p>

            <div class="data-actions">
              <button type="button" @click="openAiPlan">
                <Icon name="spark" :size="15" />
                打开 AI 分类计划
              </button>
              <button
                v-if="state.aiLastAppliedRunId"
                type="button"
                @click="undoAi"
              >
                <Icon name="refresh" :size="15" />
                撤销上次 AI 分类
              </button>
            </div>
          </section>

          <section class="setting-section">
            <div class="section-head">
              <span class="section-icon"><Icon name="folder" :size="15" /></span>
              <div>
                <h3>数据与导入</h3>
                <p>扫描开始菜单、导入导出 JSON 备份。</p>
              </div>
            </div>
            <div class="data-actions">
              <button type="button" @click="run('start')">
                <Icon name="download" :size="15" />
                扫描开始菜单
              </button>
              <button type="button" @click="run('appx')">
                <Icon name="grid" :size="15" />
                同步已安装应用
              </button>
              <button type="button" @click="run('export')">
                <Icon name="upload" :size="15" />
                导出数据
              </button>
              <button type="button" @click="run('import')">
                <Icon name="download" :size="15" />
                导入数据
              </button>
              <button
                type="button"
                :disabled="state.invalidCount === 0 || state.batchBusy"
                @click="run('cleanup')"
              >
                <Icon name="trash" :size="15" />
                清理失效项目{{ state.invalidCount > 0 ? ` (${state.invalidCount})` : "" }}
              </button>
              <button
                type="button"
                :disabled="findingDuplicates || state.batchBusy"
                @click="findDuplicates"
              >
                <Icon name="search" :size="15" />
                {{ findingDuplicates ? "正在查找…" : "查找重复项目" }}
              </button>
            </div>
            <p class="hint">
              导出会保存分类、项目和设置，不包含图标缓存。导入采用合并方式，不会清空现有数据。清理失效项目只处理手动添加、目标路径已不存在的项目，不会动自动扫描的记录。
              查找重复项目会按“同一目标、同一产品、同名程序”给出建议，只在你确认后移除记录。
            </p>

            <div v-if="duplicateGroups.length > 0" class="duplicate-panel">
              <div class="duplicate-head">
                发现 {{ duplicateGroups.length }} 组可能重复的项目
              </div>
              <div
                v-for="group in duplicateGroups"
                :key="`${group.keepId}-${group.items.map((item) => item.id).join('-')}`"
                class="duplicate-group"
              >
                <div class="duplicate-title">
                  <strong>{{ group.label }}</strong>
                  <span>{{ group.reason }}</span>
                  <button type="button" @click="removeDuplicates(group)">
                    保留推荐，移除 {{ group.items.length - 1 }} 项
                  </button>
                </div>
                <ul class="duplicate-list">
                  <li
                    v-for="item in group.items"
                    :key="item.id"
                    :class="{ keep: item.id === group.keepId, missing: !item.exists }"
                  >
                    <span class="dup-tag">{{ item.id === group.keepId ? "保留" : "重复" }}</span>
                    <span class="dup-name">{{ item.name }}</span>
                    <span class="dup-path" :title="item.target">{{ item.target }}</span>
                    <span class="dup-meta">{{ item.categoryName }} · {{ item.openCount }} 次</span>
                  </li>
                </ul>
              </div>
            </div>
            <p v-else-if="duplicateChecked" class="hint">没有发现重复项目。</p>
          </section>
        </div>

        <footer class="dialog-foot">
          <button class="ghost" type="button" @click="close">取消</button>
          <button class="primary" type="button" :disabled="saving" @click="save">
            {{ saving ? "保存中…" : "保存设置" }}
          </button>
        </footer>
      </section>
    </div>
  </Teleport>
</template>

<style scoped>
.dialog-backdrop {
  position: fixed;
  inset: 0;
  z-index: 100;
  display: grid;
  place-items: center;
  padding: 24px;
  background: rgba(2, 5, 10, 0.62);
  backdrop-filter: blur(10px);
}

.settings-dialog {
  display: flex;
  flex-direction: column;
  width: min(760px, 94vw);
  max-height: 90vh;
  border: 1px solid var(--border-strong);
  border-radius: 18px;
  background: var(--bg-elevated);
  box-shadow: var(--shadow);
  overflow: hidden;
  animation: dialog-in 180ms cubic-bezier(0.22, 1, 0.36, 1);
}

.dialog-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 16px;
  padding: 20px 22px 14px;
  border-bottom: 1px solid var(--border);
}

h2 {
  margin: 0;
  font-size: 18px;
  font-weight: 650;
  letter-spacing: -0.02em;
}

.dialog-head p,
.hint {
  margin: 5px 0 0;
  color: var(--text-dim);
  font-size: 13px;
  line-height: 1.6;
}

.close-btn {
  display: grid;
  place-items: center;
  width: 30px;
  height: 30px;
  border: 1px solid var(--border);
  border-radius: 9px;
  background: transparent;
  color: var(--text-muted);
  cursor: pointer;
}

.close-btn:hover {
  color: var(--text);
  background: var(--surface-hover);
}

.dialog-body {
  display: flex;
  flex-direction: column;
  gap: 14px;
  padding: 16px 22px;
  overflow-y: auto;
}

.setting-section {
  padding: 14px;
  border: 1px solid var(--border);
  border-radius: 13px;
  background: var(--surface);
}

.section-head {
  display: flex;
  align-items: flex-start;
  gap: 9px;
  margin-bottom: 12px;
}

.sub-head {
  margin-top: 18px;
  padding-top: 14px;
  border-top: 1px solid var(--border);
}

.section-icon {
  display: grid;
  place-items: center;
  width: 30px;
  height: 30px;
  flex-shrink: 0;
  border-radius: 8px;
  background: var(--accent-soft);
  color: var(--accent);
}

h3 {
  margin: 0;
  font-size: 14.5px;
  font-weight: 650;
  color: var(--text);
}

.section-head p {
  margin: 2px 0 0;
  color: var(--text-dim);
  font-size: 13px;
}

.theme-row {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 8px;
  margin-bottom: 12px;
}

.theme-card {
  display: flex;
  align-items: center;
  gap: 8px;
  height: 48px;
  padding: 0 9px;
  border: 1px solid var(--border);
  border-radius: 10px;
  background: var(--surface);
  color: var(--text-muted);
  font: inherit;
  font-size: 13.5px;
  cursor: pointer;
}

.theme-card.on {
  border-color: var(--accent-line);
  background: var(--accent-soft);
  color: var(--text);
}

.theme-swatch {
  position: relative;
  width: 30px;
  height: 30px;
  border-radius: 8px;
  border: 1px solid rgba(255, 255, 255, 0.12);
}

.theme-swatch i {
  position: absolute;
  right: 4px;
  bottom: 4px;
  width: 8px;
  height: 8px;
  border-radius: 50%;
}

.field-row {
  display: grid;
  grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
  gap: 12px;
  margin-bottom: 10px;
}

.field {
  display: flex;
  flex-direction: column;
  gap: 6px;
  min-width: 0;
}

.field > span {
  color: var(--text-muted);
  font-size: 13.5px;
  font-weight: 600;
}

.ai-provider-hint {
  margin: -2px 0 10px;
  color: var(--text-muted);
  font-size: 13px;
  line-height: 1.5;
}

.ai-provider-hint.warn {
  color: #fbbf24;
}

.field input[type="text"],
.field input[type="password"],
.field input[type="number"],
.field select {
  height: 34px;
  padding: 0 9px;
  border: 1px solid var(--border);
  border-radius: 8px;
  outline: none;
  background: var(--bg-elevated);
  color: var(--text);
  font: inherit;
  font-size: 13.5px;
}

.field select {
  cursor: pointer;
}

.field select option {
  background: var(--bg-elevated);
  color: var(--text);
}

.range {
  width: 100%;
  accent-color: var(--accent);
}

.accent-row {
  display: flex;
  align-items: center;
  gap: 7px;
}

.accent-dot {
  width: 22px;
  height: 22px;
  border: 2px solid transparent;
  border-radius: 50%;
  cursor: pointer;
}

.accent-dot.on {
  border-color: var(--text);
}

.accent-row input[type="color"] {
  width: 32px;
  height: 26px;
  padding: 0;
  border: 1px solid var(--border);
  border-radius: 6px;
  background: transparent;
}

.path-input {
  display: flex;
  gap: 6px;
}

.path-input input {
  flex: 1;
  min-width: 0;
}

.path-input button {
  flex-shrink: 0;
  height: 34px;
  padding: 0 9px;
  border: 1px solid var(--border);
  border-radius: 8px;
  background: var(--bg-elevated);
  color: var(--text-muted);
  font: inherit;
  font-size: 13px;
  cursor: pointer;
}

.path-input button:hover {
  color: var(--accent);
  border-color: var(--accent-line);
}

.path-input button:disabled {
  opacity: 0.55;
  cursor: default;
}

.ai-test-button {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 6px;
  height: 34px;
  padding: 0 10px;
  border: 1px solid var(--border);
  border-radius: 8px;
  background: var(--bg-elevated);
  color: var(--text-muted);
  font: inherit;
  font-size: 13.5px;
  cursor: pointer;
}

.ai-test-button:hover:not(:disabled) {
  color: var(--accent);
  border-color: var(--accent-line);
}

.ai-test-button:disabled {
  opacity: 0.55;
  cursor: default;
}

.switch-grid {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 8px 14px;
  margin-top: 10px;
}

.switch {
  display: flex;
  align-items: center;
  gap: 7px;
  color: var(--text-muted);
  font-size: 13.5px;
  cursor: pointer;
}

.switch input {
  accent-color: var(--accent);
}

.data-actions {
  display: flex;
  flex-wrap: wrap;
  gap: 7px;
}

.data-actions button:disabled {
  opacity: 0.45;
  cursor: not-allowed;
}

.data-actions button {
  display: inline-flex;
  flex: 0 1 auto;
  align-items: center;
  justify-content: center;
  gap: 6px;
  min-height: 36px;
  padding: 0 11px;
  border: 1px solid var(--border);
  border-radius: 9px;
  background: var(--bg-elevated);
  color: var(--text-muted);
  font: inherit;
  font-size: 13px;
  white-space: nowrap;
  cursor: pointer;
}

.data-actions button:hover {
  color: var(--accent);
  border-color: var(--accent-line);
  background: var(--accent-soft);
}

.maintenance-panel {
  margin-top: 12px;
  padding: 12px;
  border: 1px solid var(--border);
  border-radius: 10px;
  background: var(--bg-elevated);
}

.maintenance-line {
  display: flex;
  flex-wrap: wrap;
  justify-content: space-between;
  gap: 6px 14px;
  color: var(--text-muted);
  font-size: 13px;
}

.maintenance-error {
  margin: 8px 0 0;
  color: #fca5a5;
  font-size: 13px;
  line-height: 1.5;
}

.maintenance-actions {
  margin-top: 10px;
  grid-template-columns: minmax(160px, 240px);
}

.update-list {
  margin-top: 12px;
  padding-top: 10px;
  border-top: 1px solid var(--border);
}

.update-head {
  margin-bottom: 6px;
  color: var(--text);
  font-size: 13.5px;
  font-weight: 600;
}

.update-list ul {
  display: flex;
  flex-direction: column;
  gap: 4px;
  max-height: 190px;
  margin: 0;
  padding: 0;
  overflow-y: auto;
  list-style: none;
}

.update-list li {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  padding: 4px 8px;
  border-radius: 7px;
  background: rgba(255, 255, 255, 0.03);
  font-size: 13px;
}

.update-name {
  min-width: 0;
  overflow: hidden;
  color: var(--text);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.update-version {
  flex-shrink: 0;
  color: #fbbf24;
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}

.duplicate-panel {
  margin-top: 10px;
  padding: 10px;
  border: 1px solid var(--border);
  border-radius: 10px;
  background: var(--bg-elevated);
}

.duplicate-head {
  margin-bottom: 8px;
  color: var(--text);
  font-size: 13.5px;
  font-weight: 650;
}

.duplicate-group {
  padding: 8px 0;
  border-top: 1px solid var(--border);
}

.duplicate-group:first-of-type {
  border-top: 0;
  padding-top: 0;
}

.duplicate-title {
  display: flex;
  align-items: center;
  gap: 8px;
}

.duplicate-title strong {
  color: var(--text);
  font-size: 13.5px;
  font-weight: 650;
}

.duplicate-title span {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  color: var(--text-muted);
  font-size: 13px;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.duplicate-title button {
  flex-shrink: 0;
  height: 26px;
  padding: 0 9px;
  border: 1px solid var(--accent-line);
  border-radius: 7px;
  background: var(--accent-soft);
  color: var(--accent);
  font: inherit;
  font-size: 13px;
  cursor: pointer;
}

.duplicate-list {
  margin: 6px 0 0;
  padding: 0;
  list-style: none;
}

.duplicate-list li {
  display: flex;
  align-items: center;
  gap: 8px;
  min-height: 24px;
  color: var(--text-muted);
  font-size: 13px;
}

.duplicate-list li.keep {
  color: var(--text);
}

.duplicate-list li.missing {
  opacity: 0.55;
}

.dup-tag {
  flex-shrink: 0;
  width: 30px;
  padding: 1px 0;
  border-radius: 4px;
  background: color-mix(in srgb, var(--text-muted) 12%, transparent);
  text-align: center;
  font-size: 12px;
}

.duplicate-list li.keep .dup-tag {
  background: var(--accent-soft);
  color: var(--accent);
}

.dup-name {
  flex-shrink: 0;
  max-width: 34%;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.dup-path {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  color: var(--text-muted);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.dup-meta {
  flex-shrink: 0;
  color: var(--text-muted);
}

.dialog-foot {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
  padding: 14px 22px 18px;
  border-top: 1px solid var(--border);
}

.ghost,
.primary {
  height: 36px;
  padding: 0 16px;
  border-radius: 9px;
  font: inherit;
  font-size: 14.5px;
  font-weight: 600;
  cursor: pointer;
}

.ghost {
  border: 1px solid var(--border);
  background: transparent;
  color: var(--text-muted);
}

.primary {
  border: 0;
  background: linear-gradient(135deg, var(--accent), var(--accent-strong));
  color: #041012;
}

.primary:disabled {
  opacity: 0.6;
  cursor: wait;
}

@keyframes dialog-in {
  from {
    opacity: 0;
    transform: translateY(8px) scale(0.985);
  }
  to {
    opacity: 1;
    transform: translateY(0) scale(1);
  }
}

@media (max-width: 720px) {
  .field-row,
  .switch-grid,
  .data-actions {
    grid-template-columns: 1fr 1fr;
  }
}
</style>
