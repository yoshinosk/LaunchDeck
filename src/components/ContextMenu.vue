<script setup lang="ts">
import { computed, ref } from "vue";
import type { Category } from "@/api/types";
import { library, state } from "@/store/library";
import Icon from "./Icon.vue";

const item = computed(() => state.contextMenu.item);
const readOnly = computed(() => (item.value ? library.isInstalledItem(item.value) : false));
const showMove = ref(false);
const style = computed(() => ({
  left: `${state.contextMenu.x}px`,
  top: `${state.contextMenu.y}px`,
}));

const moveCategories = computed(() =>
  state.categories.filter(
    (category) => category.categoryType !== 2 && category.categoryType !== 3,
  ),
);

function depth(category: Category): number {
  let value = 0;
  let parent = category.parentId;
  while (parent !== null && value < 8) {
    const found = state.categories.find((entry) => entry.id === parent);
    if (!found) break;
    value += 1;
    parent = found.parentId;
  }
  return value;
}

function run(action: string) {
  const current = item.value;
  if (!current) return;
  library.closeContextMenu();

  if (action === "open") library.launchItem(current);
  else if (action === "reveal") library.revealItem(current);
  else if (action === "edit") {
    if (!readOnly.value) library.openEditItem(current);
  } else if (action === "copy") {
    library.copyText(
      current.itemType === 2 ? current.target : current.target,
      current.itemType === 2 ? "网址已复制" : "目标已复制",
    );
  } else if (action === "favorite") library.toggleFavorite(current);
  else if (action === "ai-classify") {
    if (!readOnly.value) void library.aiClassifyItem(current);
  } else if (action === "ai-remark") {
    if (!readOnly.value) void library.aiGenerateRemarkForItem(current);
  } else if (action === "remove") {
    if (!readOnly.value) library.askDeleteItem(current);
  }
}

async function moveTo(categoryId: number) {
  const current = item.value;
  if (!current) return;
  library.closeContextMenu();
  showMove.value = false;
  await library.moveItemToCategory(current, categoryId);
}
</script>

<template>
  <Teleport to="body">
    <div
      v-if="state.contextMenu.visible && item"
      class="context-menu"
      :style="style"
      @click.stop
      @contextmenu.prevent
    >
      <div class="menu-head">
        <span class="menu-name">{{ item.name }}</span>
        <span class="menu-path">{{ item.target }}</span>
        <span v-if="readOnly" class="readonly-badge">内置只读</span>
      </div>

      <button type="button" class="menu-item" @click="run('open')">
        <Icon name="play" :size="15" :filled="true" />
        <span>打开</span>
      </button>
      <button v-if="!readOnly" type="button" class="menu-item" @click="run('edit')">
        <Icon name="edit" :size="15" />
        <span>编辑项目</span>
      </button>
      <button
        v-if="item.itemType === 0 || item.itemType === 1"
        type="button"
        class="menu-item"
        @click="run('reveal')"
      >
        <Icon name="folder" :size="15" />
        <span>打开所在位置</span>
      </button>
      <button type="button" class="menu-item" @click="run('copy')">
        <Icon name="copy" :size="15" />
        <span>{{ item.itemType === 2 ? "复制网址" : "复制目标" }}</span>
      </button>
      <button type="button" class="menu-item" @click="run('favorite')">
        <Icon name="star" :size="15" :filled="item.favorite" />
        <span>{{ item.favorite ? "取消收藏" : "加入收藏" }}</span>
      </button>
      <button v-if="!readOnly" type="button" class="menu-item" @click="run('ai-classify')">
        <Icon name="spark" :size="15" />
        <span>AI 分类</span>
      </button>
      <button v-if="!readOnly" type="button" class="menu-item" @click="run('ai-remark')">
        <Icon name="spark" :size="15" />
        <span>AI 生成备注</span>
      </button>

      <div v-if="!readOnly" class="divider" />

      <div
        v-if="!readOnly"
        class="move-wrap"
        @mouseenter="showMove = true"
        @mouseleave="showMove = false"
      >
        <button type="button" class="menu-item" @click="showMove = !showMove">
          <Icon name="tag" :size="15" />
          <span>移动到分类</span>
          <Icon name="chevron-right" :size="14" class="arrow" />
        </button>
        <div v-if="showMove" class="submenu" @click.stop>
          <button
            v-for="category in moveCategories"
            :key="category.id"
            type="button"
            class="submenu-item"
            :class="{ active: category.id === item.categoryId }"
            :style="{ paddingLeft: `${10 + depth(category) * 12}px` }"
            :disabled="category.id === item.categoryId"
            @click="moveTo(category.id)"
          >
            <span class="dot-mark" />
            <span class="submenu-name">{{ category.name }}</span>
            <span class="submenu-count">{{ category.itemCount }}</span>
          </button>
        </div>
      </div>

      <div v-if="!readOnly" class="divider" />

      <button v-if="!readOnly" type="button" class="menu-item danger" @click="run('remove')">
        <Icon name="trash" :size="15" />
        <span>从库中移除</span>
      </button>
    </div>
  </Teleport>
</template>

<style scoped>
.context-menu {
  position: fixed;
  z-index: 90;
  width: 230px;
  padding: 6px;
  border: 1px solid var(--border-strong);
  border-radius: 12px;
  background: color-mix(in srgb, var(--bg-elevated) 92%, transparent);
  box-shadow: 0 22px 50px rgba(0, 0, 0, 0.45);
  backdrop-filter: blur(24px);
  animation: menu-in 130ms ease-out;
}

.menu-head {
  padding: 7px 9px 8px;
  border-bottom: 1px solid var(--border);
  margin-bottom: 4px;
}

.menu-name {
  display: block;
  overflow: hidden;
  color: var(--text);
  font-size: 14.5px;
  font-weight: 600;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.menu-path {
  display: block;
  overflow: hidden;
  margin-top: 2px;
  color: var(--text-dim);
  font-size: 12.5px;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.readonly-badge {
  display: inline-flex;
  align-items: center;
  height: 17px;
  padding: 0 6px;
  border: 1px solid var(--accent-line);
  border-radius: 5px;
  margin-top: 5px;
  background: var(--accent-soft);
  color: var(--accent);
  font-size: 12px;
  font-weight: 600;
}

.menu-item {
  display: flex;
  align-items: center;
  gap: 9px;
  width: 100%;
  height: 33px;
  padding: 0 9px;
  border: 0;
  border-radius: 7px;
  background: transparent;
  color: var(--text-muted);
  font: inherit;
  font-size: 14.5px;
  text-align: left;
  cursor: pointer;
}

.menu-item:hover {
  background: var(--surface-hover);
  color: var(--text);
}

.menu-item .arrow {
  margin-left: auto;
  color: var(--text-dim);
}

.menu-item.danger {
  color: #fca5a5;
}

.menu-item.danger:hover {
  background: var(--danger-soft);
  color: #fecaca;
}

.divider {
  height: 1px;
  margin: 4px 6px;
  background: var(--border);
}

.move-wrap {
  position: relative;
}

.submenu {
  position: absolute;
  left: calc(100% + 4px);
  top: -34px;
  z-index: 2;
  width: 220px;
  max-height: 300px;
  overflow-y: auto;
  padding: 5px;
  border: 1px solid var(--border-strong);
  border-radius: 10px;
  background: var(--bg-elevated);
  box-shadow: 0 18px 40px rgba(0, 0, 0, 0.42);
}

.submenu-item {
  display: flex;
  align-items: center;
  gap: 7px;
  width: 100%;
  height: 29px;
  border: 0;
  border-radius: 6px;
  background: transparent;
  color: var(--text-muted);
  font: inherit;
  font-size: 13.5px;
  text-align: left;
  cursor: pointer;
}

.submenu-item:hover:not(:disabled) {
  background: var(--surface-hover);
  color: var(--text);
}

.submenu-item:disabled {
  opacity: 0.42;
  cursor: default;
}

.submenu-item.active .dot-mark {
  background: var(--accent);
}

.dot-mark {
  width: 5px;
  height: 5px;
  border-radius: 50%;
  background: var(--text-dim);
}

.submenu-name {
  flex: 1;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.submenu-count {
  color: var(--text-dim);
  font-size: 12.5px;
}

@keyframes menu-in {
  from {
    opacity: 0;
    transform: translateY(-4px) scale(0.98);
  }
  to {
    opacity: 1;
    transform: translateY(0) scale(1);
  }
}
</style>
