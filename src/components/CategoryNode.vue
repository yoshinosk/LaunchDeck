<script setup lang="ts">
import { computed } from "vue";
import type { Category } from "@/api/types";
import { library, state } from "@/store/library";
import Icon from "./Icon.vue";

defineOptions({ name: "CategoryNode" });

const props = defineProps<{ category: Category; depth: number }>();

const children = computed(() =>
  state.categories
    .filter((entry) => entry.parentId === props.category.id)
    .sort((a, b) => Number(b.data.fixed) - Number(a.data.fixed) || a.sortOrder - b.sortOrder),
);
const hasChildren = computed(() => children.value.length > 0);
const expanded = computed(() => state.expandedCategories[props.category.id] ?? true);
const icon = computed(() => {
  if (props.category.data.icon) return props.category.data.icon;
  if (props.category.categoryType === 1) return "📁";
  if (props.category.categoryType === 2) return "✦";
  if (props.category.categoryType === 3) return "🧰";
  return "▦";
});

function select() {
  library.selectCategory(props.category.id);
}

function toggle(event: MouseEvent) {
  event.stopPropagation();
  library.toggleCategoryExpanded(props.category.id);
}
</script>

<template>
  <div class="category-node">
    <div
      class="category-row"
      :class="{
        active: state.categoryId === category.id,
        over: state.dragOverCategory === category.id,
      }"
      :style="{ paddingLeft: `${8 + depth * 13}px` }"
      :data-drop-category="category.id"
      :title="category.data.associateFolderPath ?? category.name"
      @click="select"
      @contextmenu="library.openCategoryMenu(category, $event)"
    >
      <button
        v-if="hasChildren"
        class="expand"
        type="button"
        :aria-label="expanded ? '收起子分类' : '展开子分类'"
        @click="toggle"
      >
        <Icon :name="expanded ? 'chevron-down' : 'chevron-right'" :size="12" />
      </button>
      <span v-else class="expand-placeholder" />

      <span class="category-icon">
        <img
          v-if="category.data.icon?.startsWith('data:')"
          :src="category.data.icon"
          alt=""
        />
        <span v-else>{{ icon }}</span>
      </span>
      <span class="category-name">{{ category.name }}</span>
      <span v-if="category.data.fixed" class="fixed-dot" title="固定分类" />
      <span class="category-count">{{ category.itemCount }}</span>
    </div>

    <template v-if="expanded">
      <CategoryNode
        v-for="child in children"
        :key="child.id"
        :category="child"
        :depth="depth + 1"
      />
    </template>
  </div>
</template>

<style scoped>
.category-row {
  display: flex;
  align-items: center;
  gap: 6px;
  min-height: 34px;
  padding-right: 7px;
  border: 1px solid transparent;
  border-radius: 9px;
  color: var(--text-muted);
  cursor: pointer;
  transition: background 140ms ease, color 140ms ease, border-color 140ms ease;
}

.category-row:hover {
  background: var(--surface-hover);
  color: var(--text);
}

.category-row.active {
  border-color: var(--accent-line);
  background: linear-gradient(90deg, var(--accent-soft), transparent);
  color: var(--text);
}

.category-row.over {
  border-color: var(--accent);
  background: var(--accent-soft);
}

.expand,
.expand-placeholder {
  display: grid;
  place-items: center;
  width: 16px;
  height: 24px;
  flex-shrink: 0;
}

.expand {
  padding: 0;
  border: 0;
  background: transparent;
  color: var(--text-dim);
  cursor: pointer;
  border-radius: 4px;
}

.expand:hover {
  color: var(--accent);
}

.category-icon {
  display: grid;
  place-items: center;
  width: 20px;
  height: 20px;
  flex-shrink: 0;
  font-size: 14px;
  line-height: 1;
  overflow: hidden;
  border-radius: 5px;
}

.category-icon img {
  width: 100%;
  height: 100%;
  object-fit: contain;
}

.category-name {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  font-size: 12px;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.category-row.active .category-name {
  font-weight: 600;
}

.fixed-dot {
  width: 5px;
  height: 5px;
  flex-shrink: 0;
  border-radius: 50%;
  background: var(--amber);
}

.category-count {
  color: var(--text-dim);
  font-size: 9.5px;
  font-variant-numeric: tabular-nums;
}

.category-row.active .category-count {
  color: var(--accent);
}
</style>
