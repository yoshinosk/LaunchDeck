<script setup lang="ts">
import type { Item } from "@/api/types";
import { beginItemDrag } from "@/composables/useItemDrag";
import { library, state } from "@/store/library";
import Icon from "./Icon.vue";
import ToolIcon from "./ToolIcon.vue";
import VirtualCollection from "./VirtualCollection.vue";

withDefaults(
  defineProps<{ items: Item[]; scrollElement?: HTMLElement | null }>(),
  { scrollElement: null },
);

function onOpen(item: Item) {
  if (state.batchMode) {
    library.toggleItemSelection(item);
    return;
  }
  if (!state.settings.doubleClickOpen) library.launchItem(item);
}

function onDoubleOpen(item: Item) {
  if (state.batchMode) return;
  if (state.settings.doubleClickOpen) library.launchItem(item);
}

function onEnter(item: Item) {
  if (state.batchMode) {
    library.toggleItemSelection(item);
    return;
  }
  library.launchItem(item);
}

function isSelected(item: Item): boolean {
  return state.batchMode && state.selectedIds.includes(item.id);
}

function onContextMenu(item: Item, event: MouseEvent) {
  if (state.batchMode) {
    event.preventDefault();
    return;
  }
  library.openContextMenu(item, event);
}

function hoverTitle(item: Item): string {
  const lines: string[] = [];
  if (state.settings.showItemPath) lines.push(item.target);
  if (item.remark) lines.push(`备注：${item.remark}`);
  return lines.join("\n") || item.name;
}
</script>

<template>
  <div class="tool-list">
    <VirtualCollection
      :items="items"
      :scroll-element="scrollElement"
      :columns="1"
      :item-height="46"
      :row-gap="2"
      :column-gap="0"
      :overscan="6"
      :item-key="(item) => item.id"
    >
      <template #default="{ item, index }">
        <article
          class="list-row"
          :class="{
            invalid:
              state.settings.checkInvalid &&
              !item.exists &&
              (item.itemType === 0 || item.itemType === 1),
            selected: isSelected(item),
            over: state.dragOverItem === item.id,
          }"
          tabindex="0"
          draggable="false"
          :data-drop-item="item.id"
          :title="hoverTitle(item)"
          @click="onOpen(item)"
          @dblclick="onDoubleOpen(item)"
          @keydown.enter="onEnter(item)"
          @contextmenu="onContextMenu(item, $event)"
          @pointerdown="beginItemDrag($event, item)"
        >
          <div v-if="state.batchMode" class="select-mark" :class="{ on: isSelected(item) }">
            <Icon v-if="isSelected(item)" name="check" :size="10" :stroke-width="2.2" />
          </div>
          <ToolIcon :item="item" :size="28" />
          <div class="name-block">
            <p class="name" :title="item.name">{{ item.name }}</p>
            <p v-if="item.remark" class="remark" :title="item.remark">{{ item.remark }}</p>
          </div>
          <span
            v-if="state.dragOverItem === item.id"
            class="drop-line"
            :class="{ after: state.dragOverAfter }"
          />
        </article>
      </template>
    </VirtualCollection>
  </div>
</template>

<style scoped>
.tool-list {
  display: flex;
  flex-direction: column;
}

.list-row {
  position: relative;
  display: flex;
  align-items: center;
  gap: 10px;
  height: 46px;
  min-width: 0;
  padding: 0 9px;
  border: 1px solid transparent;
  border-radius: 9px;
  cursor: pointer;
  outline: none;
  contain: layout paint style;
  transition: background 140ms ease, border-color 140ms ease;
}

.list-row:hover {
  border-color: var(--accent-line);
  background: var(--surface-hover);
}

.list-row:focus-visible {
  border-color: var(--accent);
}

.list-row.invalid {
  opacity: 0.55;
}

.list-row.selected {
  border-color: var(--accent);
  background: var(--accent-soft);
}

.list-row.over {
  border-color: var(--accent);
  background: var(--accent-soft);
}

.drop-line {
  position: absolute;
  top: 1px;
  right: 6px;
  left: 6px;
  height: 2px;
  border-radius: 2px;
  background: var(--accent);
  box-shadow: 0 0 6px var(--accent);
  pointer-events: none;
}

.drop-line.after {
  top: auto;
  bottom: 1px;
}

.select-mark {
  display: grid;
  flex: 0 0 auto;
  place-items: center;
  width: 15px;
  height: 15px;
  border: 1px solid var(--border-strong);
  border-radius: 4px;
  background: var(--bg-elevated);
  color: var(--accent);
}

.select-mark.on {
  border-color: var(--accent);
  background: var(--accent);
  color: #041012;
}

.name-block {
  min-width: 0;
  flex: 1;
}

.name {
  margin: 0;
  overflow: hidden;
  color: var(--text);
  font-size: 14.5px;
  font-weight: 600;
  line-height: 1.25;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.remark {
  margin: 1px 0 0;
  overflow: hidden;
  color: var(--text-muted);
  font-size: 12.5px;
  font-style: normal;
  line-height: 1.2;
  opacity: 1;
  text-overflow: ellipsis;
  white-space: nowrap;
}
</style>
