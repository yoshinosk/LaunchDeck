<script setup lang="ts">
import { computed } from "vue";
import {
  library,
  scanningCount,
  state,
  totalTools,
} from "@/store/library";
import CategoryNode from "./CategoryNode.vue";
import Icon from "./Icon.vue";

const sections = computed(() => [
  { id: "all" as const, label: "所有工具", icon: "grid", count: totalTools.value },
  { id: "favorites" as const, label: "收藏", icon: "star", count: null },
  { id: "recent" as const, label: "最近使用", icon: "clock", count: null },
]);

const roots = computed(() =>
  state.categories
    .filter((category) => category.parentId === null)
    .sort(
      (a, b) =>
        Number(b.data.fixed) - Number(a.data.fixed) ||
        a.sortOrder - b.sortOrder ||
        a.name.localeCompare(b.name),
    ),
);
</script>

<template>
  <aside class="sidebar">
    <div class="sidebar-scroll" data-drag-scroll>
      <nav class="nav-group">
        <p class="group-label">库</p>
        <button
          v-for="item in sections"
          :key="item.id"
          type="button"
          class="nav-item"
          :class="{ active: state.section === item.id && state.categoryId === null }"
          @click="library.selectSection(item.id)"
        >
          <span class="nav-icon"><Icon :name="item.icon" :size="17" /></span>
          <span class="nav-label">{{ item.label }}</span>
          <span v-if="item.count !== null" class="nav-count">{{ item.count }}</span>
        </button>
      </nav>

      <nav class="nav-group categories-group">
        <div class="group-head">
          <p class="group-label">分类</p>
          <div class="group-actions">
            <button
              class="mini-add"
              type="button"
              title="从文件夹创建关联分类"
              @click="library.createFolderCategory"
            >
              <Icon name="folder-plus" :size="14" />
            </button>
            <button
              class="mini-add"
              type="button"
              title="全部重新扫描"
              :class="{ spinning: scanningCount > 0 }"
              @click="library.scanAll"
            >
              <Icon name="refresh" :size="14" />
            </button>
            <button
              class="mini-add danger"
              type="button"
              title="清空普通分类，项目移到「未分类」"
              @click="library.resetNormalCategories()"
            >
              <Icon name="trash" :size="14" />
            </button>
            <button
              class="mini-add"
              type="button"
              title="新建分类"
              @click="library.openCategoryDialog(null, null)"
            >
              <Icon name="plus" :size="14" />
            </button>
          </div>
        </div>

        <p v-if="roots.length === 0" class="source-empty">
          还没有分类，先新建一个分类或关联一个文件夹
        </p>

        <CategoryNode
          v-for="category in roots"
          :key="category.id"
          :category="category"
          :depth="0"
        />

        <button class="add-category" type="button" @click="library.openCategoryDialog(null, null)">
          <Icon name="plus" :size="15" />
          <span>新建分类</span>
        </button>
      </nav>
    </div>
  </aside>
</template>

<style scoped>
.sidebar {
  display: flex;
  flex-direction: column;
  min-height: 0;
  border-right: 1px solid var(--border);
  background:
    linear-gradient(180deg, rgba(255, 255, 255, 0.02), transparent 32%),
    color-mix(in srgb, var(--bg) 82%, transparent);
}

.sidebar-scroll {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  padding: 18px 14px 12px;
}

.nav-group + .nav-group {
  margin-top: 22px;
}

.group-label {
  margin: 0 0 8px 10px;
  color: var(--text-dim);
  font-size: 10.5px;
  font-weight: 650;
  letter-spacing: 0.12em;
  text-transform: uppercase;
}

.nav-item {
  display: flex;
  align-items: center;
  gap: 10px;
  width: 100%;
  height: 40px;
  padding: 0 10px;
  border: 1px solid transparent;
  border-radius: 11px;
  background: transparent;
  color: var(--text-muted);
  font: inherit;
  font-size: 13px;
  text-align: left;
  cursor: pointer;
  transition: background 150ms ease, color 150ms ease, border-color 150ms ease;
}

.nav-item:hover {
  background: var(--surface-hover);
  color: var(--text);
}

.nav-item.active {
  border-color: var(--accent-line);
  background: linear-gradient(90deg, var(--accent-soft), transparent);
  color: var(--text);
}

.nav-icon {
  color: var(--text-dim);
  transition: color 150ms ease;
}

.nav-item.active .nav-icon {
  color: var(--accent);
}

.nav-label {
  flex: 1;
}

.nav-count {
  min-width: 26px;
  padding: 2px 7px;
  border-radius: 999px;
  background: rgba(255, 255, 255, 0.05);
  color: var(--text-dim);
  font-size: 10.5px;
  font-variant-numeric: tabular-nums;
  text-align: center;
}

.nav-item.active .nav-count {
  background: var(--accent-soft);
  color: var(--accent);
}

.categories-group {
  padding-bottom: 6px;
}

.group-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  margin-bottom: 8px;
  padding-right: 4px;
}

.group-head .group-label {
  margin-bottom: 0;
}

.group-actions {
  display: flex;
  gap: 4px;
}

.mini-add {
  display: grid;
  place-items: center;
  width: 24px;
  height: 24px;
  padding: 0;
  border: 1px solid var(--border);
  border-radius: 7px;
  background: rgba(255, 255, 255, 0.03);
  color: var(--text-muted);
  cursor: pointer;
  transition: all 150ms ease;
}

.mini-add:hover {
  border-color: var(--accent-line);
  color: var(--accent);
  background: var(--accent-soft);
}

.mini-add.spinning :deep(.icon) {
  animation: spin 900ms linear infinite;
}

.mini-add.danger:hover {
  border-color: rgba(248, 113, 113, 0.45);
  color: #fca5a5;
  background: rgba(248, 113, 113, 0.1);
}

.source-empty {
  margin: 4px 10px 10px;
  color: var(--text-dim);
  font-size: 11.5px;
  line-height: 1.6;
}

.add-category {
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 7px;
  width: 100%;
  height: 36px;
  margin-top: 8px;
  border: 1px dashed var(--border-strong);
  border-radius: 10px;
  background: transparent;
  color: var(--text-muted);
  font: inherit;
  font-size: 11.5px;
  cursor: pointer;
  transition: all 150ms ease;
}

.add-category:hover {
  border-color: var(--accent-line);
  color: var(--accent);
  background: var(--accent-soft);
}
</style>
