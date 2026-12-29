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
  background: var(--sidebar-glass);
}

.sidebar-scroll {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  padding: 10px 10px 12px;
}

.nav-group + .nav-group {
  margin-top: 18px;
}

.group-label {
  margin: 0 0 6px 10px;
  color: var(--text-dim);
  font-size: 12px;
  font-weight: 600;
  letter-spacing: 0.04em;
}

.nav-item {
  display: flex;
  align-items: center;
  gap: 9px;
  width: 100%;
  height: 34px;
  padding: 0 9px;
  border: 1px solid transparent;
  border-radius: 7px;
  background: transparent;
  color: var(--text-muted);
  font: inherit;
  font-size: 14.5px;
  text-align: left;
  cursor: pointer;
  transition: background 130ms ease, color 130ms ease;
}

.nav-item:hover {
  background: color-mix(in srgb, var(--text) 6%, transparent);
  color: var(--text);
}

.nav-item.active {
  border-color: transparent;
  background: color-mix(in srgb, var(--text) 12%, transparent);
  color: var(--text);
  font-weight: 500;
}

.nav-icon {
  color: var(--text-dim);
  transition: color 130ms ease;
}

.nav-item.active .nav-icon {
  color: var(--accent);
}

.nav-label {
  flex: 1;
}

.nav-count {
  min-width: 22px;
  padding: 0 4px;
  border-radius: 6px;
  background: transparent;
  color: var(--text-dim);
  font-size: 13px;
  font-variant-numeric: tabular-nums;
  text-align: right;
}

.nav-item.active .nav-count {
  background: transparent;
  color: var(--text-muted);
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
  border: 0;
  border-radius: 6px;
  background: transparent;
  color: var(--text-dim);
  cursor: pointer;
  transition: all 130ms ease;
}

.mini-add:hover {
  color: var(--text);
  background: color-mix(in srgb, var(--text) 9%, transparent);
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
  font-size: 13.5px;
  line-height: 1.6;
}

.add-category {
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 7px;
  width: 100%;
  height: 32px;
  margin-top: 6px;
  border: 0;
  border-radius: 7px;
  background: transparent;
  color: var(--text-dim);
  font: inherit;
  font-size: 13.5px;
  cursor: pointer;
  transition: all 130ms ease;
}

.add-category:hover {
  color: var(--text);
  background: color-mix(in srgb, var(--text) 7%, transparent);
}
</style>
