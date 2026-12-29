<script setup lang="ts">
import type { Category } from "@/api/types";
import { computed, ref, watch } from "vue";
import { library, selectedCount, state } from "@/store/library";
import Icon from "./Icon.vue";

const targetId = ref<number | null>(null);

const moveCategories = computed(() =>
  state.categories.filter(
    (category) => category.categoryType !== 2 && category.categoryType !== 3,
  ),
);

watch(
  () => state.batchMove.visible,
  (visible) => {
    if (visible) targetId.value = null;
  },
);

function depth(category: Category): number {
  let level = 0;
  let parentId = category.parentId;
  while (parentId) {
    const parent = state.categories.find((entry) => entry.id === parentId);
    if (!parent) break;
    level += 1;
    parentId = parent.parentId;
  }
  return level;
}

function confirmMove() {
  if (targetId.value === null || state.batchBusy) return;
  void library.batchMoveItems(targetId.value);
}
</script>

<template>
  <Teleport to="body">
    <Transition name="batch-move">
      <div
        v-if="state.batchMove.visible"
        class="batch-move-overlay"
        @click="library.closeBatchMove"
      >
        <div class="batch-move-dialog" role="dialog" aria-modal="true" @click.stop>
          <div class="dialog-heading">
            <div class="dialog-icon">
              <Icon name="folder" :size="20" />
            </div>
            <div>
              <h3>移动 {{ selectedCount }} 个项目</h3>
              <p>选择目标分类，确认后批量移动。</p>
            </div>
          </div>

          <div v-if="moveCategories.length > 0" class="category-list">
            <button
              v-for="category in moveCategories"
              :key="category.id"
              type="button"
              class="category-item"
              :class="{ on: targetId === category.id }"
              :disabled="state.batchBusy"
              @click="targetId = category.id"
            >
              <span
                class="category-name"
                :style="{ paddingLeft: `${depth(category) * 14}px` }"
              >
                {{ category.name }}
              </span>
              <span class="category-count">{{ category.itemCount }}</span>
              <Icon
                v-if="targetId === category.id"
                name="check"
                :size="14"
                :stroke-width="2.1"
              />
            </button>
          </div>
          <div v-else class="empty">还没有可以接收项目的分类。</div>

          <p class="move-hint">
            跨分类移动自动扫描项目时，会把它转为手动项目，避免下次扫描又移回原分类。
          </p>

          <div class="dialog-actions">
            <button type="button" class="cancel" @click="library.closeBatchMove">取消</button>
            <button
              type="button"
              class="confirm"
              :disabled="targetId === null || state.batchBusy"
              @click="confirmMove"
            >
              移动到该分类
            </button>
          </div>
        </div>
      </div>
    </Transition>
  </Teleport>
</template>

<style scoped>
.batch-move-overlay {
  position: fixed;
  inset: 0;
  z-index: 90;
  display: grid;
  place-items: center;
  padding: 24px;
  background: rgba(4, 6, 9, 0.62);
  backdrop-filter: blur(8px);
}

.batch-move-dialog {
  width: min(460px, 100%);
  padding: 22px;
  border: 1px solid var(--border-strong);
  border-radius: 18px;
  background:
    radial-gradient(circle at 50% 0%, rgba(255, 255, 255, 0.05), transparent 55%),
    #0d1117;
  box-shadow: 0 30px 80px rgba(0, 0, 0, 0.6);
}

.dialog-heading {
  display: flex;
  align-items: center;
  gap: 12px;
}

.dialog-icon {
  display: grid;
  flex: 0 0 auto;
  place-items: center;
  width: 42px;
  height: 42px;
  border-radius: 12px;
  background: var(--accent-soft);
  color: var(--accent);
}

h3 {
  margin: 0;
  font-size: 16px;
  font-weight: 650;
  letter-spacing: -0.01em;
}

.dialog-heading p {
  margin: 3px 0 0;
  color: var(--text-dim);
  font-size: 13px;
}

.category-list {
  max-height: 300px;
  margin-top: 16px;
  overflow-y: auto;
  border: 1px solid var(--border);
  border-radius: 10px;
  background: rgba(255, 255, 255, 0.02);
}

.category-item {
  display: flex;
  align-items: center;
  gap: 8px;
  width: 100%;
  height: 36px;
  padding: 0 10px;
  border: 0;
  border-bottom: 1px solid var(--border);
  background: transparent;
  color: var(--text-muted);
  font: inherit;
  font-size: 13.5px;
  text-align: left;
  cursor: pointer;
}

.category-item:last-child {
  border-bottom: 0;
}

.category-item:hover:not(:disabled) {
  background: var(--surface-hover);
  color: var(--text);
}

.category-item.on {
  background: var(--accent-soft);
  color: var(--accent);
}

.category-item:disabled {
  opacity: 0.55;
  cursor: wait;
}

.category-name {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.category-count {
  flex: 0 0 auto;
  color: var(--text-dim);
  font-size: 13px;
  font-variant-numeric: tabular-nums;
}

.empty {
  margin-top: 16px;
  padding: 24px 12px;
  border: 1px dashed var(--border);
  border-radius: 10px;
  color: var(--text-dim);
  font-size: 13.5px;
  text-align: center;
}

.move-hint {
  margin: 12px 0 0;
  color: var(--text-dim);
  font-size: 13px;
  line-height: 1.65;
}

.dialog-actions {
  display: flex;
  justify-content: flex-end;
  gap: 9px;
  margin-top: 18px;
}

button.cancel,
button.confirm {
  height: 36px;
  padding: 0 16px;
  border-radius: 9px;
  font: inherit;
  font-size: 14.5px;
  font-weight: 600;
  cursor: pointer;
}

button.cancel {
  border: 1px solid var(--border-strong);
  background: transparent;
  color: var(--text-muted);
}

button.cancel:hover {
  background: rgba(255, 255, 255, 0.05);
  color: var(--text);
}

button.confirm {
  border: 0;
  background: linear-gradient(135deg, var(--accent), var(--accent-strong));
  color: #041012;
}

button.confirm:disabled {
  opacity: 0.5;
  cursor: not-allowed;
}

.batch-move-enter-active,
.batch-move-leave-active {
  transition: opacity 170ms ease;
}

.batch-move-enter-active .batch-move-dialog,
.batch-move-leave-active .batch-move-dialog {
  transition: transform 210ms cubic-bezier(0.22, 1, 0.36, 1);
}

.batch-move-enter-from,
.batch-move-leave-to {
  opacity: 0;
}

.batch-move-enter-from .batch-move-dialog,
.batch-move-leave-to .batch-move-dialog {
  transform: translateY(10px) scale(0.98);
}
</style>
