<script setup lang="ts">
import { computed, reactive, ref, watch } from "vue";
import type { AiItemContext, AppEntry, ItemInput } from "@/api/types";
import { api } from "@/api";
import { library, state } from "@/store/library";
import { pushToast } from "@/store/toast";
import { baseName } from "@/utils/format";
import Icon from "./Icon.vue";
import ToolIcon from "./ToolIcon.vue";

const visible = computed(() => state.itemDialog.visible);
const editing = computed(() => state.itemDialog.editing);
const form = reactive({
  categoryId: 0,
  pendingCategoryName: "",
  itemType: 0,
  name: "",
  target: "",
  args: "",
  startLocation: "",
  runAsAdmin: false,
  relativePath: false,
  fixedIcon: false,
  remark: "",
  aliases: "",
  icon: "",
  multiText: "",
  appId: "",
});
const apps = ref<AppEntry[]>([]);
const appQuery = ref("");
const loadingApps = ref(false);
const fetchingUrl = ref(false);
const aiCategoryBusy = ref(false);
const aiRemarkBusy = ref(false);
const types = [
  { id: 0, label: "文件", icon: "▣", hint: "exe、lnk、脚本等" },
  { id: 1, label: "文件夹", icon: "📁", hint: "打开一个目录" },
  { id: 2, label: "网址", icon: "◍", hint: "打开网页" },
  { id: 3, label: "系统命令", icon: "⌘", hint: "cmd、控制面板等" },
  { id: 4, label: "开始菜单应用", icon: "▦", hint: "UWP / Appx" },
  { id: 5, label: "多项目", icon: "✧", hint: "依次启动多个项目" },
];

const systemPresets = [
  { name: "命令提示符", target: "cmd.exe" },
  { name: "文件资源管理器", target: "explorer.exe" },
  { name: "控制面板", target: "control.exe" },
  { name: "记事本", target: "notepad.exe" },
  { name: "任务管理器", target: "taskmgr.exe" },
];

watch(
  () => state.itemDialog.visible,
  (open) => {
    if (!open) return;
    const item = state.itemDialog.editing;
    form.categoryId = item?.categoryId ?? state.itemDialog.categoryId ?? 0;
    form.pendingCategoryName = "";
    if (!form.categoryId) {
      form.categoryId =
        state.categories.find(
          (category) => category.categoryType !== 2 && category.categoryType !== 3,
        )?.id ?? 0;
    }
    form.itemType = item?.itemType ?? 0;
    form.name = item?.name ?? "";
    form.target = item?.target ?? "";
    form.args = item?.args ?? "";
    form.startLocation = item?.startLocation ?? "";
    form.runAsAdmin = item?.runAsAdmin ?? false;
    form.relativePath = item?.relativePath ?? false;
    form.fixedIcon = item?.fixedIcon ?? false;
    form.remark = item?.remark ?? "";
    form.aliases = item?.aliases ?? "";
    form.icon = item?.icon ?? "";
    form.appId = item?.itemType === 4 ? item.target : "";
    form.multiText = "";
    if (item?.itemType === 5) {
      try {
        const parsed = JSON.parse(item.target);
        form.multiText = Array.isArray(parsed)
          ? parsed.map((entry) => (typeof entry === "string" ? entry : entry.target)).join("\n")
          : "";
      } catch {
        form.multiText = "";
      }
    }
    appQuery.value = "";
    if (item?.itemType === 4) void loadApps();
  },
  { immediate: true },
);

watch(
  () => form.itemType,
  (type) => {
    if (type === 4) void loadApps();
  },
);

const categories = computed(() =>
  state.categories.filter(
    (category) => category.categoryType !== 2 && category.categoryType !== 3,
  ),
);

function depth(categoryId: number): number {
  let value = 0;
  let current = state.categories.find((category) => category.id === categoryId);
  for (let index = 0; index < 10 && current?.parentId; index += 1) {
    value += 1;
    current = state.categories.find((entry) => entry.id === current?.parentId);
  }
  return value;
}

const filteredApps = computed(() => {
  const query = appQuery.value.trim().toLowerCase();
  if (!query) return apps.value.slice(0, 80);
  return apps.value
    .filter(
      (app) =>
        app.name.toLowerCase().includes(query) ||
        app.appId.toLowerCase().includes(query),
    )
    .slice(0, 80);
});

const iconPreview = computed(() => form.icon.trim());

async function loadApps() {
  if (apps.value.length > 0 || loadingApps.value) return;
  loadingApps.value = true;
  try {
    apps.value = await api.listStartApps();
  } catch {
    apps.value = [];
  } finally {
    loadingApps.value = false;
  }
}

async function pickFile() {
  const path = await api.pickFile();
  if (!path) return;
  form.target = path;
  if (!form.name.trim()) form.name = baseName(path);
}

async function pickFolder() {
  const path = await api.pickFolder();
  if (!path) return;
  form.target = path;
  if (!form.name.trim()) form.name = baseName(path);
}

async function pickStartLocation() {
  const path = await api.pickFolder();
  if (path) form.startLocation = path;
}

async function pickIcon() {
  const icon = await api.pickIcon();
  if (icon) {
    form.icon = icon;
    form.fixedIcon = true;
  }
}

async function fetchUrl() {
  if (!form.target.trim()) return;
  fetchingUrl.value = true;
  try {
    const info = await api.fetchUrlInfo(form.target.trim());
    form.target = info.url;
    if (!form.name.trim() || form.name === baseName(form.target)) form.name = info.title;
    if (info.icon) {
      form.icon = info.icon;
      form.fixedIcon = true;
    }
  } catch (error) {
    pushToast(String(error), "error");
  } finally {
    fetchingUrl.value = false;
  }
}

function chooseApp(app: AppEntry) {
  form.appId = app.appId;
  form.target = app.appId;
  form.name = app.name;
  form.icon = "▦";
  form.fixedIcon = true;
}

function applyPreset(preset: { name: string; target: string }) {
  form.name = preset.name;
  form.target = preset.target;
}

async function addMultiFiles() {
  const paths = await api.pickFiles();
  if (paths.length === 0) return;
  const current = form.multiText
    .split("\n")
    .map((value) => value.trim())
    .filter(Boolean);
  form.multiText = [...current, ...paths].join("\n");
}

function close() {
  library.closeItemDialog();
}

function aiContext(): AiItemContext {
  const item = editing.value;
  return {
    name: form.name.trim() || item?.name || "",
    target: form.target.trim(),
    itemType: form.itemType,
    remark: form.remark.trim(),
    company: item?.company ?? "",
    productName: item?.productName ?? "",
    fileVersion: item?.fileVersion ?? "",
    categoryId: form.categoryId,
  };
}

async function suggestCategory() {
  if (aiCategoryBusy.value) return;
  if (!form.name.trim() && !form.target.trim()) {
    pushToast("先填写名称或目标，再让 AI 推荐分类", "error");
    return;
  }
  aiCategoryBusy.value = true;
  try {
    const suggestion = await api.aiSuggestCategory(aiContext());
    if (suggestion.categoryId === -1 || suggestion.uncertain) {
      pushToast(suggestion.reason || "AI 无法确定合适的分类", "info");
      return;
    }
    const confidence = suggestion.confidence
      ? `，置信度 ${Math.round(suggestion.confidence * 100)}%`
      : "";
    if (suggestion.categoryId === 0) {
      form.categoryId = 0;
      form.pendingCategoryName = suggestion.categoryName;
      pushToast(
        `AI 建议新建「${suggestion.categoryName}」${confidence}，保存时会创建`,
        "info",
      );
    } else {
      form.categoryId = suggestion.categoryId;
      form.pendingCategoryName = "";
      pushToast(
        `AI 建议：${suggestion.categoryName}${confidence}（${suggestion.reason}）`,
        "info",
      );
    }
  } catch (error) {
    pushToast(String(error), "error");
  } finally {
    aiCategoryBusy.value = false;
  }
}

function onCategorySelect() {
  if (form.categoryId > 0) form.pendingCategoryName = "";
}
async function generateRemark() {
  if (aiRemarkBusy.value) return;
  if (!form.name.trim() && !form.target.trim()) {
    pushToast("先填写名称或目标，再让 AI 生成备注", "error");
    return;
  }
  aiRemarkBusy.value = true;
  try {
    const remark = await api.aiGenerateRemark(aiContext());
    form.remark = remark;
    pushToast(`AI 备注：${remark}`, "info");
  } catch (error) {
    pushToast(String(error), "error");
  } finally {
    aiRemarkBusy.value = false;
  }
}

async function submit() {
  if (!form.name.trim()) return;
  let target = form.target.trim();
  let args = form.args.trim();
  if (form.itemType === 2) {
    target = target.startsWith("http://") || target.startsWith("https://")
      ? target
      : `https://${target}`;
  }
  if (form.itemType === 4) {
    target = form.appId || target;
  }
  if (form.itemType === 5) {
    const lines = form.multiText
      .split("\n")
      .map((value) => value.trim())
      .filter(Boolean);
    if (lines.length === 0) return;
    target = JSON.stringify(lines);
    if (!args) args = "300";
  }
  if (!target) return;

  let categoryId = form.categoryId;
  if (categoryId === 0 && form.pendingCategoryName.trim()) {
    const created = await api.createCategory({
      name: form.pendingCategoryName.trim(),
      categoryType: 0,
    });
    categoryId = created.id;
    await library.refreshCategories();
  }
  if (!categoryId) {
    pushToast("请选择一个分类后再保存", "error");
    return;
  }

  const input: ItemInput = {
    categoryId,
    itemType: form.itemType,
    name: form.name.trim(),
    target,
    args,
    startLocation: form.startLocation.trim(),
    runAsAdmin: form.runAsAdmin,
    icon: form.icon.trim() || null,
    htmlIcon: null,
    remark: form.remark.trim(),
    relativePath: form.relativePath,
    fixedIcon: form.fixedIcon,
    aliases: form.aliases.trim(),
  };
  await library.saveItem(input, editing.value);
}
</script>

<template>
  <Teleport to="body">
    <div v-if="visible" class="dialog-backdrop" @mousedown.self="close">
      <section class="dialog" @click.stop>
        <header class="dialog-head">
          <div>
            <h2>{{ editing ? "编辑项目" : "添加项目" }}</h2>
            <p>文件、文件夹、网址、系统命令、开始菜单应用和多项目都可以放在同一个分类里。</p>
          </div>
          <button class="close-btn" type="button" @click="close">
            <Icon name="close" :size="16" />
          </button>
        </header>

        <div class="dialog-body">
          <div class="field-row">
            <div class="field">
              <div class="field-head">
                <span>所属分类</span>
                <button
                  class="ai-mini"
                  type="button"
                  :disabled="aiCategoryBusy"
                  @click="suggestCategory"
                >
                  <Icon name="spark" :size="12" />
                  {{ aiCategoryBusy ? "分析中…" : "AI 推荐" }}
                </button>
              </div>
              <select v-model="form.categoryId" @change="onCategorySelect">
                <option v-if="form.pendingCategoryName" :value="0">
                  新建分类：{{ form.pendingCategoryName }}
                </option>
                <option
                  v-for="category in categories"
                  :key="category.id"
                  :value="category.id"
                >
                  {{ "　".repeat(depth(category.id)) }}{{ category.name }}
                </option>
              </select>
              <input
                v-if="form.categoryId === 0 && form.pendingCategoryName"
                v-model="form.pendingCategoryName"
                class="pending-category"
                type="text"
                maxlength="12"
                placeholder="2-12 个字的分类名"
              />
            </div>
            <label class="field">
              <span>显示名称</span>
              <input v-model="form.name" type="text" placeholder="给这个项目起个名字" />
            </label>
          </div>

          <div class="type-row">
            <button
              v-for="type in types"
              :key="type.id"
              type="button"
              class="type-chip"
              :class="{ on: form.itemType === type.id }"
              @click="form.itemType = type.id"
            >
              <span class="type-glyph">{{ type.icon }}</span>
              <span class="type-copy">
                <b>{{ type.label }}</b>
                <small>{{ type.hint }}</small>
              </span>
            </button>
          </div>

          <template v-if="form.itemType === 0 || form.itemType === 1">
            <label class="field">
              <span>{{ form.itemType === 0 ? "文件路径" : "文件夹路径" }}</span>
              <div class="path-input">
                <input v-model="form.target" type="text" placeholder="选择或输入路径" />
                <button type="button" @click="form.itemType === 0 ? pickFile() : pickFolder()">
                  浏览
                </button>
              </div>
            </label>
            <label v-if="form.itemType === 0" class="field">
              <span>启动参数</span>
              <input v-model="form.args" type="text" placeholder='例如 --portable "D:\\Data"' />
            </label>
            <label class="field">
              <span>起始位置（可选）</span>
              <div class="path-input">
                <input v-model="form.startLocation" type="text" placeholder="留空则使用目标所在目录" />
                <button type="button" @click="pickStartLocation">选择</button>
              </div>
            </label>
          </template>

          <template v-else-if="form.itemType === 2">
            <label class="field">
              <span>网址</span>
              <div class="path-input">
                <input v-model="form.target" type="text" placeholder="https://example.com" />
                <button type="button" :disabled="fetchingUrl" @click="fetchUrl">
                  {{ fetchingUrl ? "获取中…" : "获取标题与图标" }}
                </button>
              </div>
              <small class="hint">会自动读取网页标题和 favicon，读取失败也不影响保存。</small>
            </label>
          </template>

          <template v-else-if="form.itemType === 3">
            <label class="field">
              <span>命令</span>
              <input v-model="form.target" type="text" placeholder="cmd.exe / control.exe / 其他命令" />
            </label>
            <div class="preset-row">
              <button
                v-for="preset in systemPresets"
                :key="preset.target"
                type="button"
                class="preset"
                @click="applyPreset(preset)"
              >
                {{ preset.name }}
              </button>
            </div>
            <label class="field">
              <span>启动参数</span>
              <input v-model="form.args" type="text" placeholder="/c start ..." />
            </label>
          </template>

          <template v-else-if="form.itemType === 4">
            <label class="field">
              <span>搜索开始菜单应用</span>
              <input v-model="appQuery" type="text" placeholder="输入应用名称筛选" />
            </label>
            <div class="app-list">
              <button
                v-for="app in filteredApps"
                :key="app.appId"
                type="button"
                class="app-row"
                :class="{ on: form.appId === app.appId }"
                @click="chooseApp(app)"
              >
                <span class="app-glyph">▦</span>
                <span class="app-name">{{ app.name }}</span>
                <span class="app-kind">{{ app.kind }}</span>
              </button>
              <p v-if="loadingApps" class="app-empty">正在读取开始菜单应用…</p>
              <p v-else-if="filteredApps.length === 0" class="app-empty">没有匹配的应用</p>
            </div>
            <label class="field">
              <span>或手动填写 AppID</span>
              <input v-model="form.appId" type="text" placeholder="Microsoft.WindowsCalculator_8wekyb3d8bbwe!App" />
            </label>
          </template>

          <template v-else-if="form.itemType === 5">
            <label class="field">
              <span>项目列表（每行一个路径 / 网址）</span>
              <textarea v-model="form.multiText" rows="5" placeholder="D:\\Tools\\a.exe&#10;https://example.com&#10;D:\\Tools\\b.exe" />
            </label>
            <div class="multi-actions">
              <button type="button" class="ghost-small" @click="addMultiFiles">从文件选择器添加</button>
              <label class="interval">
                间隔（毫秒）
                <input v-model="form.args" type="number" min="50" max="10000" placeholder="300" />
              </label>
            </div>
          </template>

          <div class="field-row">
            <div class="field">
              <div class="field-head">
                <span>备注</span>
                <button
                  class="ai-mini"
                  type="button"
                  :disabled="aiRemarkBusy"
                  @click="generateRemark"
                >
                  <Icon name="spark" :size="12" />
                  {{ aiRemarkBusy ? "生成中…" : "AI 生成" }}
                </button>
              </div>
              <input v-model="form.remark" type="text" placeholder="可选，例如：工作常用" />
            </div>
            <label class="field">
              <span>自定义图标</span>
              <div class="path-input">
                <input v-model="form.icon" type="text" placeholder="Emoji 或 data URL" />
                <button type="button" @click="pickIcon">选择</button>
              </div>
            </label>
          </div>

          <label class="field">
            <span>搜索别名（可选）</span>
            <input
              v-model="form.aliases"
              type="text"
              placeholder="例如：w wx 微信，用空格或逗号分隔"
            />
            <small class="hint">
              输入别名可直接命中项目；配合多个词可以精确定位，例如输入「w 微信」。
              拼音（weixin / wx）会自动生成，无需手动填写。
            </small>
          </label>

          <div class="icon-line">
            <span class="icon-label">图标预览</span>
            <span class="icon-preview">
              <ToolIcon
                v-if="editing"
                :item="{ ...editing, icon: iconPreview || null, name: form.name || editing.name }"
                :size="42"
              />
              <img v-else-if="iconPreview.startsWith('data:')" :src="iconPreview" alt="" />
              <span v-else>{{ iconPreview || "▣" }}</span>
            </span>
            <button v-if="form.icon" class="link-btn" type="button" @click="form.icon = ''">清除图标</button>
          </div>

          <div class="check-row">
            <label class="check"><input v-model="form.runAsAdmin" type="checkbox" /> 以管理员身份运行</label>
            <label class="check"><input v-model="form.relativePath" type="checkbox" /> 使用相对路径</label>
            <label class="check"><input v-model="form.fixedIcon" type="checkbox" /> 固定图标</label>
          </div>
        </div>

        <footer class="dialog-foot">
          <button class="ghost" type="button" @click="close">取消</button>
          <button class="primary" type="button" @click="submit">
            {{ editing ? "保存修改" : "添加项目" }}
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

.dialog {
  display: flex;
  flex-direction: column;
  width: min(700px, 94vw);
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

.dialog-head p {
  margin: 5px 0 0;
  color: var(--text-dim);
  font-size: 13.5px;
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
  gap: 15px;
  padding: 18px 22px;
  overflow-y: auto;
}

.field-row {
  display: grid;
  grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
  gap: 12px;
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

.field-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  min-height: 20px;
}

.field-head > span {
  color: var(--text-muted);
  font-size: 13.5px;
  font-weight: 600;
}

.ai-mini {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-height: 22px;
  padding: 2px 8px;
  border: 1px solid var(--accent-line);
  border-radius: 6px;
  background: var(--accent-soft);
  color: var(--accent);
  font: inherit;
  font-size: 13px;
  font-weight: 600;
  cursor: pointer;
}

.ai-mini:disabled {
  opacity: 0.55;
  cursor: default;
}

.field input,
.field select,
.field textarea {
  width: 100%;
  min-height: 36px;
  padding: 8px 10px;
  border: 1px solid var(--border);
  border-radius: 9px;
  outline: none;
  background: var(--surface);
  color: var(--text);
  font: inherit;
  font-size: 14.5px;
  resize: vertical;
}

.field input:focus,
.field select:focus,
.field textarea:focus {
  border-color: var(--accent-line);
  box-shadow: 0 0 0 3px var(--accent-soft);
}

.field select option {
  background: var(--bg-elevated);
  color: var(--text);
}

.hint {
  color: var(--text-dim);
  font-size: 13px;
  line-height: 1.55;
}

.type-row {
  display: grid;
  grid-template-columns: repeat(6, minmax(0, 1fr));
  gap: 6px;
}

.type-chip {
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  gap: 4px;
  padding: 8px;
  border: 1px solid var(--border);
  border-radius: 9px;
  background: var(--surface);
  color: var(--text-muted);
  text-align: left;
  cursor: pointer;
  transition: all 150ms ease;
}

.type-chip.on {
  border-color: var(--accent-line);
  background: var(--accent-soft);
}

.type-glyph {
  font-size: 15px;
  line-height: 1;
}

.type-copy {
  display: flex;
  flex-direction: column;
  gap: 1px;
}

.type-copy b {
  color: var(--text);
  font-size: 13px;
  font-weight: 600;
}

.type-copy small {
  display: none;
  color: var(--text-dim);
  font-size: 12px;
}

.path-input {
  display: flex;
  gap: 6px;
}

.path-input input {
  flex: 1;
  min-width: 0;
}

.path-input button,
.ghost-small {
  flex-shrink: 0;
  min-height: 36px;
  padding: 0 11px;
  border: 1px solid var(--border);
  border-radius: 9px;
  background: var(--surface);
  color: var(--text-muted);
  font: inherit;
  font-size: 13.5px;
  cursor: pointer;
}

.path-input button:hover,
.ghost-small:hover {
  color: var(--accent);
  border-color: var(--accent-line);
}

.preset-row {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
}

.preset {
  height: 28px;
  padding: 0 9px;
  border: 1px solid var(--border);
  border-radius: 7px;
  background: var(--surface);
  color: var(--text-muted);
  font: inherit;
  font-size: 13px;
  cursor: pointer;
}

.preset:hover {
  color: var(--accent);
  border-color: var(--accent-line);
}

.app-list {
  max-height: 190px;
  overflow-y: auto;
  border: 1px solid var(--border);
  border-radius: 10px;
  padding: 4px;
}

.app-row {
  display: flex;
  align-items: center;
  gap: 8px;
  width: 100%;
  height: 32px;
  padding: 0 8px;
  border: 0;
  border-radius: 6px;
  background: transparent;
  color: var(--text-muted);
  text-align: left;
  cursor: pointer;
}

.app-row:hover,
.app-row.on {
  background: var(--accent-soft);
  color: var(--text);
}

.app-glyph {
  color: var(--accent);
}

.app-name {
  flex: 1;
  overflow: hidden;
  font-size: 13.5px;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.app-kind {
  color: var(--text-dim);
  font-size: 12px;
}

.app-empty {
  margin: 10px;
  color: var(--text-dim);
  font-size: 13.5px;
}

.multi-actions {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
}

.interval {
  display: flex;
  align-items: center;
  gap: 6px;
  color: var(--text-dim);
  font-size: 13px;
}

.interval input {
  width: 90px;
  height: 32px;
  padding: 0 8px;
  border: 1px solid var(--border);
  border-radius: 8px;
  background: var(--surface);
  color: var(--text);
  font: inherit;
  font-size: 13.5px;
}

.icon-line {
  display: flex;
  align-items: center;
  gap: 10px;
}

.icon-label {
  color: var(--text-muted);
  font-size: 13.5px;
  font-weight: 600;
}

.icon-preview {
  display: grid;
  place-items: center;
  width: 42px;
  height: 42px;
  border: 1px solid var(--border);
  border-radius: 10px;
  background: var(--surface);
  font-size: 20px;
  overflow: hidden;
}

.icon-preview img {
  width: 100%;
  height: 100%;
  object-fit: contain;
}

.link-btn {
  border: 0;
  background: transparent;
  color: var(--accent);
  font: inherit;
  font-size: 13px;
  cursor: pointer;
}

.check-row {
  display: flex;
  flex-wrap: wrap;
  gap: 16px;
}

.check {
  display: flex;
  align-items: center;
  gap: 7px;
  color: var(--text-muted);
  font-size: 13.5px;
  cursor: pointer;
}

.check input {
  accent-color: var(--accent);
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

@media (max-width: 760px) {
  .field-row,
  .type-row {
    grid-template-columns: 1fr 1fr;
  }
}
</style>
