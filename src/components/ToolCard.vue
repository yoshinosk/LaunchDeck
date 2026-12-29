<script setup lang="ts">
import type { Item } from "@/api/types";
import { computed } from "vue";
import { beginItemDrag } from "@/composables/useItemDrag";
import { library, state } from "@/store/library";
import Icon from "./Icon.vue";
import ToolIcon from "./ToolIcon.vue";

const props = withDefaults(defineProps<{ item: Item; index: number; iconSize?: number }>(), {
  iconSize: 54,
});

const selected = computed(
  () => state.batchMode && state.selectedIds.includes(props.item.id),
);

const hoverTitle = computed(() => {
  const lines: string[] = [];
  if (state.settings.showItemPath) lines.push(props.item.target);
  if (props.item.remark) lines.push(`备注：${props.item.remark}`);
  if (selected.value) lines.push("已选中");
  return lines.join("\n") || props.item.name;
});

function onOpen() {
  if (state.batchMode) {
    library.toggleItemSelection(props.item);
    return;
  }
  if (!state.settings.doubleClickOpen) library.launchItem(props.item);
}

function onDoubleOpen() {
  if (state.batchMode) return;
  if (state.settings.doubleClickOpen) library.launchItem(props.item);
}

function onEnter() {
  if (state.batchMode) {
    library.toggleItemSelection(props.item);
    return;
  }
  library.launchItem(props.item);
}

function onContextMenu(event: MouseEvent) {
  if (state.batchMode) {
    event.preventDefault();
    return;
  }
  library.openContextMenu(props.item, event);
}
</script>

<template>
  <article
    class="tool-card"
    :class="{
      'no-name': state.settings.hideItemName,
      invalid:
        state.settings.checkInvalid &&
        !item.exists &&
        (item.itemType === 0 || item.itemType === 1),
      selected,
      dragging: state.dragItemId === item.id,
      over: state.dragOverItem === item.id,
    }"
    tabindex="0"
    draggable="false"
    :title="hoverTitle"
    :data-drop-item="item.id"
    @click="onOpen"
    @dblclick="onDoubleOpen"
    @keydown.enter="onEnter"
    @contextmenu="onContextMenu"
    @pointerdown="beginItemDrag($event, item)"
  >
    <ToolIcon :item="item" :size="iconSize" />

    <span
      v-if="state.dragOverItem === item.id"
      class="drop-line"
      :class="{ after: state.dragOverAfter }"
    />

    <div v-if="state.batchMode" class="select-mark" :class="{ on: selected }">
      <Icon v-if="selected" name="check" :size="11" :stroke-width="2.2" />
    </div>

    <div v-if="!state.settings.hideItemName" class="card-info">
      <p class="name" :title="item.name">{{ item.name }}</p>
      <p v-if="item.remark" class="remark" :title="item.remark">{{ item.remark }}</p>
    </div>
  </article>
</template>

<style scoped>
.tool-card {
  position: relative;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: flex-start;
  box-sizing: border-box;
  height: 100%;
  min-width: 0;
  gap: 4px;
  overflow: hidden;
  padding: 5px;
  border: 1px solid transparent;
  border-radius: 8px;
  background: transparent;
  cursor: pointer;
  outline: none;
  contain: layout paint style;
  transition: background 140ms ease, border-color 140ms ease;
}

.tool-card:hover {
  border-color: var(--accent-line);
  background: var(--surface-hover);
}

.tool-card:focus-visible,
.tool-card.dragging {
  border-color: var(--accent);
  box-shadow: 0 0 0 3px var(--accent-soft);
}

.tool-card.over {
  border-color: var(--accent);
  background: var(--accent-soft);
}

.drop-line {
  position: absolute;
  top: 4px;
  bottom: 4px;
  left: 1px;
  width: 2px;
  border-radius: 2px;
  background: var(--accent);
  box-shadow: 0 0 6px var(--accent);
  pointer-events: none;
}

.drop-line.after {
  right: 1px;
  left: auto;
}

.tool-card.selected {
  border-color: var(--accent);
  background: var(--accent-soft);
  box-shadow: 0 0 0 2px var(--accent-soft);
}

.select-mark {
  position: absolute;
  top: 4px;
  left: 4px;
  display: grid;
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

.tool-card.invalid {
  opacity: 0.55;
}

.tool-card.no-name {
  justify-content: center;
}

.card-info {
  width: 100%;
  min-width: 0;
  text-align: center;
}

.name {
  margin: 0;
  overflow: hidden;
  color: var(--text);
  font-size: 14.5px;
  font-weight: 600;
  letter-spacing: -0.01em;
  line-height: 1.25;
  text-overflow: ellipsis;
  white-space: nowrap;
  text-shadow: var(--text-shadow);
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
