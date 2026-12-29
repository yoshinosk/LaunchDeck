<script setup lang="ts">
import { computed } from "vue";
import { library, state } from "@/store/library";
import Icon from "./Icon.vue";

const category = computed(() => state.categoryMenu.category);
const isBuiltin = computed(() => category.value?.categoryType === 3);
const style = computed(() => ({
  left: `${state.categoryMenu.x}px`,
  top: `${state.categoryMenu.y}px`,
}));

function close() {
  library.closeCategoryMenu();
}

function select() {
  if (!category.value) return;
  library.selectCategory(category.value.id);
  close();
}

function addChild() {
  if (!category.value) return;
  const parentId = category.value.id;
  close();
  library.openCategoryDialog(parentId, null);
}

function edit() {
  if (!category.value) return;
  const current = category.value;
  close();
  library.openCategoryDialog(current.parentId, current);
}

function remove() {
  if (!category.value) return;
  const current = category.value;
  close();
  library.askDeleteCategory(current);
}

async function toggleFixed() {
  if (!category.value) return;
  const current = category.value;
  close();
  await library.toggleFixedCategory(current);
}

async function openFolder() {
  if (!category.value?.data.associateFolderPath) return;
  close();
  const source = state.sources.find((item) => item.categoryId === category.value?.id);
  if (source) await library.openSourceFolder(source.id);
}

async function move(direction: number) {
  if (!category.value) return;
  const current = category.value;
  close();
  await library.moveCategory(current, direction);
}

async function rescan() {
  if (!category.value) return;
  const source = state.sources.find((item) => item.categoryId === category.value?.id);
  close();
  if (source) await library.rescanSource(source.id);
}

function aiRemark() {
  if (!category.value) return;
  const current = category.value;
  close();
  library.openAiRemark(current.id);
}
</script>

<template>
  <Teleport to="body">
    <div
      v-if="state.categoryMenu.visible && category"
      class="category-menu"
      :style="style"
      @click.stop
      @contextmenu.prevent
    >
      <div class="menu-head">
        <span class="menu-name">{{ category.name }}</span>
        <span class="menu-meta">
          {{
            category.categoryType === 1
              ? "关联文件夹"
              : category.categoryType === 2
                ? "聚合分类"
                : category.categoryType === 3
                  ? "内置程序"
                  : "普通分类"
          }}
          · {{ category.itemCount }} 项
        </span>
      </div>

      <button type="button" class="menu-item" @click="select">
        <Icon name="grid" :size="15" />
        <span>查看分类</span>
      </button>
      <button type="button" class="menu-item" @click="aiRemark">
        <Icon name="spark" :size="15" />
        <span>AI 生成备注</span>
      </button>
      <button v-if="!isBuiltin" type="button" class="menu-item" @click="addChild">
        <Icon name="plus" :size="15" />
        <span>新建子分类</span>
      </button>
      <button v-if="!isBuiltin" type="button" class="menu-item" @click="edit">
        <Icon name="edit" :size="15" />
        <span>编辑分类</span>
      </button>
      <button type="button" class="menu-item" @click="toggleFixed">
        <Icon name="star" :size="15" :filled="category.data.fixed" />
        <span>{{ category.data.fixed ? "取消固定" : "固定分类" }}</span>
      </button>
      <button type="button" class="menu-item" @click="move(-1)">
        <Icon name="chevron-up" :size="15" />
        <span>上移分类</span>
      </button>
      <button type="button" class="menu-item" @click="move(1)">
        <Icon name="chevron-down" :size="15" />
        <span>下移分类</span>
      </button>
      <button
        v-if="category.categoryType === 1 && category.data.associateFolderPath"
        type="button"
        class="menu-item"
        @click="openFolder"
      >
        <Icon name="folder" :size="15" />
        <span>打开关联文件夹</span>
      </button>
      <button
        v-if="category.categoryType === 1"
        type="button"
        class="menu-item"
        @click="rescan"
      >
        <Icon name="refresh" :size="15" />
        <span>重新扫描文件夹</span>
      </button>
      <button v-if="isBuiltin" type="button" class="menu-item" @click="rescan">
        <Icon name="refresh" :size="15" />
        <span>重新扫描已安装程序</span>
      </button>

      <div v-if="!isBuiltin" class="divider" />

      <button v-if="!isBuiltin" type="button" class="menu-item danger" @click="remove">
        <Icon name="trash" :size="15" />
        <span>删除分类</span>
      </button>
    </div>
  </Teleport>
</template>

<style scoped>
.category-menu {
  position: fixed;
  z-index: 92;
  width: 212px;
  padding: 6px;
  border: 1px solid var(--border-strong);
  border-radius: 12px;
  background: color-mix(in srgb, var(--bg-elevated) 94%, transparent);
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

.menu-meta {
  display: block;
  margin-top: 2px;
  color: var(--text-dim);
  font-size: 12.5px;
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
