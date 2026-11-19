<script setup lang="ts" generic="T">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";

const props = withDefaults(
  defineProps<{
    items: T[];
    scrollElement?: HTMLElement | null;
    columns?: number;
    minColumnWidth?: number;
    columnGap?: number;
    rowGap?: number;
    itemHeight: number;
    overscan?: number;
    itemKey?: (item: T, index: number) => string | number;
  }>(),
  {
    scrollElement: null,
    columns: 0,
    minColumnWidth: 184,
    columnGap: 13,
    rowGap: 13,
    overscan: 2,
  },
);

defineSlots<{ default(props: { item: T; index: number }): any }>();

const root = ref<HTMLElement | null>(null);
const width = ref(0);
const viewportHeight = ref(0);
const scrollTop = ref(0);
const rootOffset = ref(0);

let scrollElement: HTMLElement | null = null;
let resizeObserver: ResizeObserver | null = null;
let frame = 0;

const columnsCount = computed(() => {
  if (props.columns > 0) return props.columns;
  if (width.value <= 0) return 1;
  return Math.max(
    1,
    Math.floor((width.value + props.columnGap) / (props.minColumnWidth + props.columnGap)),
  );
});

const rowStride = computed(() => props.itemHeight + props.rowGap);
const totalRows = computed(() => Math.ceil(props.items.length / columnsCount.value));
const totalHeight = computed(() =>
  totalRows.value === 0
    ? 0
    : totalRows.value * props.itemHeight + (totalRows.value - 1) * props.rowGap,
);

const startRow = computed(() =>
  Math.max(
    0,
    Math.floor((scrollTop.value - rootOffset.value) / rowStride.value) - props.overscan,
  ),
);
const endRow = computed(() =>
  Math.min(
    totalRows.value,
    Math.max(
      startRow.value + 1,
      Math.ceil(
        (scrollTop.value - rootOffset.value + viewportHeight.value) / rowStride.value,
      ) + props.overscan,
    ),
  ),
);

const startIndex = computed(() => startRow.value * columnsCount.value);
const endIndex = computed(() =>
  Math.min(props.items.length, endRow.value * columnsCount.value),
);
const windowOffset = computed(() => startRow.value * rowStride.value);
const windowItems = computed(() =>
  props.items.slice(startIndex.value, endIndex.value).map((item, index) => ({
    item,
    index: startIndex.value + index,
  })),
);

const windowStyle = computed(() => ({
  transform: `translate3d(0, ${windowOffset.value}px, 0)`,
  gridTemplateColumns: `repeat(${columnsCount.value}, minmax(0, 1fr))`,
  gridAutoRows: `${props.itemHeight}px`,
  columnGap: `${props.columnGap}px`,
  rowGap: `${props.rowGap}px`,
}));

function measure() {
  if (!root.value) return;
  width.value = root.value.clientWidth;
  if (!scrollElement) return;
  const rootRect = root.value.getBoundingClientRect();
  const scrollRect = scrollElement.getBoundingClientRect();
  rootOffset.value = rootRect.top - scrollRect.top + scrollElement.scrollTop;
  viewportHeight.value = scrollElement.clientHeight;
  scrollTop.value = scrollElement.scrollTop;
}

function onScroll() {
  if (frame) return;
  frame = requestAnimationFrame(() => {
    frame = 0;
    if (scrollElement) scrollTop.value = scrollElement.scrollTop;
  });
}

function detachScroll() {
  if (!scrollElement) return;
  scrollElement.removeEventListener("scroll", onScroll);
  scrollElement = null;
}

function attachScroll(element: HTMLElement | null | undefined) {
  detachScroll();
  if (!element) return;
  scrollElement = element;
  element.addEventListener("scroll", onScroll, { passive: true });
  resizeObserver?.disconnect();
  resizeObserver = new ResizeObserver(() => measure());
  resizeObserver.observe(element);
  if (root.value) resizeObserver.observe(root.value);
  nextTick(measure);
}

watch(() => props.scrollElement, (element) => attachScroll(element), { flush: "post" });
watch(() => props.items, () => nextTick(measure), { flush: "post" });

onMounted(() => {
  attachScroll(props.scrollElement);
  nextTick(measure);
});

onBeforeUnmount(() => {
  detachScroll();
  resizeObserver?.disconnect();
  if (frame) cancelAnimationFrame(frame);
});

function keyFor(item: T, index: number) {
  return props.itemKey ? props.itemKey(item, index) : index;
}
</script>

<template>
  <div ref="root" class="virtual-collection" :style="{ height: `${totalHeight}px` }">
    <div v-if="windowItems.length" class="virtual-window" :style="windowStyle">
      <template v-for="entry in windowItems" :key="keyFor(entry.item, entry.index)">
        <slot :item="entry.item" :index="entry.index" />
      </template>
    </div>
  </div>
</template>

<style scoped>
.virtual-collection {
  position: relative;
  width: 100%;
  min-height: 0;
}

.virtual-window {
  position: absolute;
  inset: 0 0 auto;
  display: grid;
  align-items: stretch;
  will-change: transform;
}

.virtual-window > :deep(*) {
  min-width: 0;
}
</style>
