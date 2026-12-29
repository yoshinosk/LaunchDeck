<script setup lang="ts">
import { computed, reactive, ref, watch } from "vue";
import type { CategoryData, CategoryInput } from "@/api/types";
import { api } from "@/api";
import { library, state, defaultCategoryData } from "@/store/library";
import { baseName } from "@/utils/format";
import Icon from "./Icon.vue";
import CategoryIconPicker from "./CategoryIconPicker.vue";
import ShortcutInput from "./ShortcutInput.vue";

const editing = computed(() => state.categoryDialog.editing);
const visible = computed(() => state.categoryDialog.visible);
const showIconPicker = ref(false);
const form = reactive({
  name: "",
  icon: "",
  categoryType: 0,
  parentId: null as number | null,
  folderPath: "",
  aggregateItemCount: 24,
  excludeSearch: false,
  fixed: false,
  shortcutKey: "",
  globalShortcut: false,
});
const categoryDefaultIcon = computed(() => {
  if (form.categoryType === 1) return "📁";
  if (form.categoryType === 2) return "✦";
  if (form.categoryType === 3) return "🧰";
  return "▦";
});
watch(
  () => state.categoryDialog.visible,
  (open) => {
    if (!open) return;
    const current = state.categoryDialog.editing;
    const data = current?.data ?? defaultCategoryData();
    form.name = current?.name ?? "";
    form.icon = data.icon ?? "";
    form.categoryType = current?.categoryType ?? 0;
    form.parentId =
      current?.parentId ?? state.categoryDialog.parentId ?? null;
    form.folderPath = data.associateFolderPath ?? "";
    form.aggregateItemCount = data.aggregateItemCount ?? 24;
    form.excludeSearch = data.excludeSearch ?? false;
    form.fixed = data.fixed ?? false;
    form.shortcutKey = current?.shortcutKey ?? "";
    form.globalShortcut = current?.globalShortcutKey ?? false;
    showIconPicker.value = false;
  },
  { immediate: true },
);

function isDescendant(categoryId: number, ancestorId: number): boolean {
  let current = state.categories.find((category) => category.id === categoryId);
  for (let depth = 0; depth < 10 && current?.parentId; depth += 1) {
    if (current.parentId === ancestorId) return true;
    current = state.categories.find((category) => category.id === current?.parentId);
  }
  return false;
}

const parentOptions = computed(() =>
  state.categories.filter(
    (category) =>
      category.id !== editing.value?.id &&
      !(editing.value && isDescendant(category.id, editing.value.id)),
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

async function pickFolder() {
  const path = await api.pickFolder();
  if (!path) return;
  form.folderPath = path;
  form.categoryType = 1;
  if (!form.name.trim()) form.name = baseName(path);
}

async function pickIcon() {
  const icon = await api.pickIcon();
  if (icon) form.icon = icon;
}

function chooseBuiltinIcon(value: string) {
  form.icon = value;
  showIconPicker.value = false;
}

function close() {
  library.closeCategoryDialog();
}

async function submit() {
  if (!form.name.trim()) return;
  if (form.categoryType === 1 && !form.folderPath.trim()) return;

  const data: CategoryData = {
    ...(editing.value?.data ?? defaultCategoryData()),
    icon: form.icon.trim() || null,
    itemLayout: editing.value?.data.itemLayout ?? "grid",
    itemSort: editing.value?.data.itemSort ?? "default",
    itemColumns: editing.value?.data.itemColumns ?? null,
    itemIconSize: editing.value?.data.itemIconSize ?? null,
    itemShowOnly: editing.value?.data.itemShowOnly ?? "all",
    fixed: form.fixed,
    aggregateItemCount: Math.max(1, Number(form.aggregateItemCount) || 24),
    excludeSearch: form.excludeSearch,
    associateFolderPath:
      form.categoryType === 1 ? form.folderPath.trim() || null : null,
  };
  const input: CategoryInput = {
    parentId: form.parentId,
    name: form.name.trim(),
    categoryType: form.categoryType,
    data,
    shortcutKey: form.shortcutKey.trim() || null,
    globalShortcutKey: form.globalShortcut && Boolean(form.shortcutKey.trim()),
  };
  await library.saveCategory(input, editing.value);
}
</script>

<template>
  <Teleport to="body">
    <div v-if="visible" class="dialog-backdrop" @mousedown.self="close">
      <section class="dialog" @click.stop>
        <header class="dialog-head">
          <div>
            <h2>{{ editing ? "编辑分类" : "新建分类" }}</h2>
            <p>普通分类用来整理项目，关联文件夹会自动扫描并实时同步。</p>
          </div>
          <button class="close-btn" type="button" @click="close">
            <Icon name="close" :size="16" />
          </button>
        </header>

        <div class="dialog-body">
          <div class="field-row">
            <label class="field">
              <span>分类名称</span>
              <input v-model="form.name" type="text" placeholder="例如：开发工具" />
            </label>
            <label class="field parent-field">
              <span>父分类</span>
              <select v-model="form.parentId">
                <option :value="null">顶层分类</option>
                <option
                  v-for="category in parentOptions"
                  :key="category.id"
                  :value="category.id"
                >
                  {{ "　".repeat(depth(category.id)) }}{{ category.name }}
                </option>
              </select>
            </label>
          </div>

          <div class="type-row">
            <label class="type-card" :class="{ on: form.categoryType === 0 }">
              <input v-model="form.categoryType" type="radio" :value="0" />
              <span class="type-glyph">▦</span>
              <span class="type-copy">
                <b>普通分类</b>
                <small>手动添加文件、网址、应用等项目</small>
              </span>
            </label>
            <label class="type-card" :class="{ on: form.categoryType === 1 }">
              <input v-model="form.categoryType" type="radio" :value="1" />
              <span class="type-glyph">📁</span>
              <span class="type-copy">
                <b>关联文件夹</b>
                <small>自动扫描指定文件夹并监听变化</small>
              </span>
            </label>
            <label class="type-card" :class="{ on: form.categoryType === 2 }">
              <input v-model="form.categoryType" type="radio" :value="2" />
              <span class="type-glyph">✦</span>
              <span class="type-copy">
                <b>聚合分类</b>
                <small>把所有分类中的项目汇总展示</small>
              </span>
            </label>
          </div>

          <label v-if="form.categoryType === 1" class="field">
            <span>关联文件夹</span>
            <div class="path-input">
              <input v-model="form.folderPath" type="text" placeholder="D:\\Tools" />
              <button type="button" @click="pickFolder">选择文件夹</button>
            </div>
            <small class="hint">保存后会立即开始扫描，并持续监听新增和删除。</small>
          </label>

          <label v-if="form.categoryType === 2" class="field">
            <span>聚合项目数量</span>
            <input v-model.number="form.aggregateItemCount" type="number" min="1" max="500" />
            <small class="hint">聚合分类会按当前排序展示所有分类中的项目，最多显示这个数量。</small>
          </label>

          <div class="field-row">
            <label class="field">
              <span>分类图标</span>
              <div class="icon-input">
                <span class="icon-preview">
                  <img v-if="form.icon.startsWith('data:')" :src="form.icon" alt="" />
                  <span v-else>{{ form.icon || categoryDefaultIcon }}</span>
                </span>
                <button
                  type="button"
                  :class="{ on: showIconPicker }"
                  @click="showIconPicker = !showIconPicker"
                >
                  内置图标
                </button>
                <button type="button" @click="pickIcon">选择图片</button>
              </div>
              <small class="hint">
                内置图标包含应用自带的 SVG 线性图标和 DawnLauncher 同源 Emoji 库，也可以选择图片作为图标。
              </small>
            </label>
            <label class="field parent-field">
              <span>快捷键（可选）</span>
              <ShortcutInput v-model="form.shortcutKey" placeholder="点击后按下快捷键" />
            </label>
          </div>

          <div class="check-row">
            <label class="check"><input v-model="form.fixed" type="checkbox" /> 固定分类</label>
            <label class="check"><input v-model="form.excludeSearch" type="checkbox" /> 排除全局搜索</label>
            <label class="check">
              <input
                v-model="form.globalShortcut"
                type="checkbox"
                :disabled="!form.shortcutKey.trim()"
              />
              设为全局快捷键
            </label>
          </div>
        </div>

        <footer class="dialog-foot">
          <button class="ghost" type="button" @click="close">取消</button>
          <button class="primary" type="button" @click="submit">
            {{ editing ? "保存修改" : "创建分类" }}
          </button>
        </footer>
      </section>
    </div>

    <div
      v-if="visible && showIconPicker"
      class="picker-overlay"
      @click.self="showIconPicker = false"
    >
      <CategoryIconPicker
        :model-value="form.icon"
        @select="chooseBuiltinIcon"
        @close="showIconPicker = false"
      />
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

.picker-overlay {
  position: fixed;
  inset: 0;
  z-index: 140;
  display: grid;
  place-items: center;
  padding: 24px;
  background: rgba(2, 5, 10, 0.42);
}

.dialog {
  display: flex;
  flex-direction: column;
  width: min(640px, 94vw);
  max-height: 88vh;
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
  grid-template-columns: minmax(0, 1.3fr) minmax(0, 1fr);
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

.field input,
.field select {
  height: 36px;
  padding: 0 10px;
  border: 1px solid var(--border);
  border-radius: 9px;
  outline: none;
  background: var(--surface);
  color: var(--text);
  font: inherit;
  font-size: 14.5px;
}

.field input:focus,
.field select:focus {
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
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 8px;
}

.type-card {
  position: relative;
  display: flex;
  align-items: flex-start;
  gap: 9px;
  padding: 11px;
  border: 1px solid var(--border);
  border-radius: 11px;
  background: var(--surface);
  cursor: pointer;
  transition: all 150ms ease;
}

.type-card input {
  position: absolute;
  opacity: 0;
}

.type-card.on {
  border-color: var(--accent-line);
  background: var(--accent-soft);
}

.type-glyph {
  display: grid;
  place-items: center;
  width: 30px;
  height: 30px;
  border-radius: 8px;
  background: var(--surface-hover);
  font-size: 17px;
}

.type-copy {
  display: flex;
  flex-direction: column;
  gap: 3px;
  min-width: 0;
}

.type-copy b {
  font-size: 13.5px;
  font-weight: 650;
  color: var(--text);
}

.type-copy small {
  color: var(--text-dim);
  font-size: 12.5px;
  line-height: 1.45;
}

.path-input,
.icon-input {
  display: flex;
  gap: 6px;
}

.path-input input {
  flex: 1;
  min-width: 0;
}

.path-input button,
.icon-input button {
  flex-shrink: 0;
  height: 36px;
  padding: 0 11px;
  border: 1px solid var(--border);
  border-radius: 9px;
  background: var(--surface);
  color: var(--text-muted);
  font: inherit;
  font-size: 13.5px;
  cursor: pointer;
}

.icon-input button {
  flex: 1;
}

.path-input button:hover,
.icon-input button:hover,
.icon-input button.on {
  color: var(--accent);
  border-color: var(--accent-line);
  background: var(--accent-soft);
}

.icon-preview {
  display: grid;
  place-items: center;
  width: 36px;
  height: 36px;
  flex-shrink: 0;
  border: 1px solid var(--border);
  border-radius: 9px;
  background: var(--surface);
  font-size: 18px;
  overflow: hidden;
}

.icon-preview img {
  width: 100%;
  height: 100%;
  object-fit: contain;
}

.check-row {
  display: flex;
  gap: 18px;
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

@media (max-width: 700px) {
  .field-row,
  .type-row {
    grid-template-columns: 1fr;
  }
}
</style>
