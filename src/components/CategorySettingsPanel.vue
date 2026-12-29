<script setup lang="ts">
import { computed } from "vue";
import { library, currentCategory, currentData } from "@/store/library";
import Icon from "./Icon.vue";

const category = computed(() => currentCategory.value);
const data = computed(() => currentData.value);

async function patch(value: Parameters<typeof library.updateCategoryData>[0]) {
  await library.updateCategoryData(value);
}

function onSort(event: Event) {
  const value = (event.target as HTMLSelectElement).value;
  patch({ itemSort: value as typeof data.value.itemSort });
}

function onColumns(event: Event) {
  const value = Number((event.target as HTMLSelectElement).value);
  patch({ itemColumns: value > 0 ? value : null });
}

function onIconSize(event: Event) {
  patch({ itemIconSize: Number((event.target as HTMLSelectElement).value) });
}

function onAggregate(event: Event) {
  patch({ aggregateItemCount: Number((event.target as HTMLInputElement).value) || 24 });
}

function onFixed(event: Event) {
  patch({ fixed: (event.target as HTMLInputElement).checked });
}

function onExcludeSearch(event: Event) {
  patch({ excludeSearch: (event.target as HTMLInputElement).checked });
}
</script>

<template>
  <div v-if="category" class="settings-panel" @click.stop>
    <div class="panel-head">
      <div>
        <p class="panel-title">分类显示设置</p>
        <p class="panel-sub">{{ category.name }}</p>
      </div>
      <span class="panel-badge">{{ category.itemCount }} 项</span>
    </div>

    <div class="setting-block">
      <label>布局</label>
      <div class="segmented">
        <button
          type="button"
          :class="{ on: data.itemLayout === 'grid' }"
          @click="patch({ itemLayout: 'grid' })"
        >
          <Icon name="grid" :size="15" /> 网格
        </button>
        <button
          type="button"
          :class="{ on: data.itemLayout === 'list' }"
          @click="patch({ itemLayout: 'list' })"
        >
          <Icon name="list" :size="15" /> 列表
        </button>
      </div>
    </div>

    <div class="setting-block">
      <label>排序</label>
      <select
        :value="data.itemSort"
        @change="onSort"
      >
        <option value="default">默认顺序</option>
        <option value="smart">智能排序</option>
        <option value="name">按名称</option>
        <option value="recent">最近使用</option>
        <option value="most">启动最多</option>
        <option value="size">文件最大</option>
      </select>
    </div>

    <div class="setting-grid">
      <div class="setting-block">
        <label>列数</label>
        <select
          :value="data.itemColumns ?? 0"
          @change="onColumns"
        >
          <option :value="0">自动</option>
          <option v-for="count in [2, 3, 4, 5, 6, 7, 8]" :key="count" :value="count">
            {{ count }} 列
          </option>
        </select>
      </div>
      <div class="setting-block">
        <label>图标大小</label>
        <select
          :value="data.itemIconSize ?? 54"
          @change="onIconSize"
        >
          <option :value="40">小 40</option>
          <option :value="54">中 54</option>
          <option :value="64">大 64</option>
          <option :value="80">超大 80</option>
        </select>
      </div>
    </div>

    <div class="setting-block">
      <label>显示内容</label>
      <div class="pill-row">
        <button
          type="button"
          :class="{ on: data.itemShowOnly === 'all' }"
          @click="patch({ itemShowOnly: 'all' })"
        >
          全部
        </button>
        <button
          type="button"
          :class="{ on: data.itemShowOnly === 'file' }"
          @click="patch({ itemShowOnly: 'file' })"
        >
          只看文件
        </button>
        <button
          type="button"
          :class="{ on: data.itemShowOnly === 'folder' }"
          @click="patch({ itemShowOnly: 'folder' })"
        >
          只看文件夹
        </button>
      </div>
    </div>

    <div v-if="category.categoryType === 2" class="setting-block">
      <label>聚合项目数量</label>
      <input
        type="number"
        min="1"
        max="500"
        :value="data.aggregateItemCount"
        @change="onAggregate"
      />
    </div>

    <div class="switch-row">
      <label class="switch">
        <input
          type="checkbox"
          :checked="data.fixed"
          @change="onFixed"
        />
        <span>固定在侧栏顶部</span>
      </label>
      <label class="switch">
        <input
          type="checkbox"
          :checked="data.excludeSearch"
          @change="onExcludeSearch"
        />
        <span>排除全局搜索</span>
      </label>
    </div>
  </div>
</template>

<style scoped>
.settings-panel {
  position: absolute;
  z-index: 40;
  top: calc(100% + 8px);
  right: 0;
  width: 300px;
  padding: 14px;
  border: 1px solid var(--border-strong);
  border-radius: 14px;
  background: color-mix(in srgb, var(--bg-elevated) 96%, transparent);
  box-shadow: 0 22px 55px rgba(0, 0, 0, 0.45);
  backdrop-filter: blur(24px);
  animation: panel-in 150ms ease-out;
}

.panel-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 10px;
  padding-bottom: 10px;
  border-bottom: 1px solid var(--border);
}

.panel-title {
  margin: 0;
  color: var(--text);
  font-size: 15px;
  font-weight: 650;
}

.panel-sub {
  margin: 3px 0 0;
  color: var(--text-dim);
  font-size: 13px;
}

.panel-badge {
  padding: 2px 7px;
  border-radius: 999px;
  background: var(--accent-soft);
  color: var(--accent);
  font-size: 12.5px;
}

.setting-block {
  display: flex;
  flex-direction: column;
  gap: 6px;
  margin-top: 12px;
}

.setting-block > label {
  color: var(--text-dim);
  font-size: 13px;
  font-weight: 600;
  letter-spacing: 0.04em;
}

.setting-grid {
  display: grid;
  grid-template-columns: 1fr 1fr;
  gap: 10px;
}

.segmented,
.pill-row {
  display: flex;
  gap: 3px;
  padding: 3px;
  border: 1px solid var(--border);
  border-radius: 8px;
  background: var(--surface);
}

.segmented button,
.pill-row button {
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 5px;
  flex: 1;
  height: 27px;
  border: 0;
  border-radius: 6px;
  background: transparent;
  color: var(--text-dim);
  font: inherit;
  font-size: 13px;
  cursor: pointer;
}

.segmented button.on,
.pill-row button.on {
  background: var(--accent-soft);
  color: var(--accent);
}

select,
input[type="number"] {
  height: 31px;
  padding: 0 8px;
  border: 1px solid var(--border);
  border-radius: 8px;
  outline: none;
  background: var(--surface);
  color: var(--text);
  font: inherit;
  font-size: 13.5px;
}

select option {
  background: var(--bg-elevated);
  color: var(--text);
}

.switch-row {
  display: flex;
  flex-direction: column;
  gap: 8px;
  margin-top: 14px;
  padding-top: 12px;
  border-top: 1px solid var(--border);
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

@keyframes panel-in {
  from {
    opacity: 0;
    transform: translateY(-5px);
  }
  to {
    opacity: 1;
    transform: translateY(0);
  }
}
</style>
