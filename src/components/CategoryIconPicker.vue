<script setup lang="ts">
import { computed, nextTick, ref, watch } from "vue";
import { categoryIconCount, categoryIconGroups } from "@/data/categoryIcons";
import { builtinSvgOptions, svgDataUrlKey } from "@/data/builtinIcons";
import Icon from "./Icon.vue";
import VirtualCollection from "./VirtualCollection.vue";

type IconKind = "svg" | "emoji";

interface PickerIcon {
  value: string;
  name: string;
  group: string;
  kind: IconKind;
  keywords: string;
}

interface PickerGroup {
  id: string;
  label: string;
  icons: PickerIcon[];
}

const props = withDefaults(defineProps<{ modelValue?: string }>(), {
  modelValue: "",
});
const emit = defineEmits<{
  select: [value: string];
  close: [];
}>();

const builtinIcons: PickerIcon[] = builtinSvgOptions.map((option) => ({
  value: option.value,
  name: option.name,
  group: "内置 SVG",
  kind: "svg",
  keywords: [option.name, ...option.keywords].join(" ").toLocaleLowerCase(),
}));

const emojiGroups: PickerGroup[] = categoryIconGroups.map((group) => ({
  id: group.id,
  label: group.label,
  icons: group.icons.map((icon) => ({
    value: icon.value,
    name: icon.name,
    group: group.label,
    kind: "emoji" as const,
    keywords: icon.name.toLocaleLowerCase(),
  })),
}));

const pickerGroups: PickerGroup[] = [
  { id: "builtin", label: "内置", icons: builtinIcons },
  ...emojiGroups,
];

const query = ref("");
const activeGroup = ref(pickerGroups[0]?.id ?? "builtin");
const searchInput = ref<HTMLInputElement | null>(null);
const scrollRef = ref<HTMLElement | null>(null);

const allIcons = computed<PickerIcon[]>(() => {
  const seen = new Set<string>();
  return pickerGroups.flatMap((group) =>
    group.icons.filter((icon) => {
      if (seen.has(icon.value)) return false;
      seen.add(icon.value);
      return true;
    }),
  );
});

const activeIcons = computed<PickerIcon[]>(() => {
  const keyword = query.value.trim().toLocaleLowerCase();
  if (keyword) {
    return allIcons.value.filter(
      (icon) =>
        icon.name.toLocaleLowerCase().includes(keyword) ||
        icon.keywords.includes(keyword) ||
        icon.group.toLocaleLowerCase().includes(keyword),
    );
  }
  return (
    pickerGroups.find((group) => group.id === activeGroup.value)?.icons ??
    pickerGroups[0]?.icons ??
    []
  );
});

function isSelected(icon: PickerIcon) {
  if (icon.value === props.modelValue) return true;
  if (icon.kind !== "svg") return false;
  return svgDataUrlKey(icon.value) === svgDataUrlKey(props.modelValue);
}

function choose(icon: PickerIcon) {
  emit("select", icon.value);
}

watch([query, activeGroup], () => {
  nextTick(() => {
    scrollRef.value?.scrollTo({ top: 0 });
    if (query.value) searchInput.value?.focus();
  });
});

nextTick(() => searchInput.value?.focus());
</script>

<template>
  <div class="icon-picker" @keydown.esc.stop.prevent="emit('close')">
    <div class="picker-head">
      <div>
        <span class="picker-title">内置图标</span>
        <small>
          {{ builtinIcons.length }} 个内置 SVG · {{ categoryIconCount }} 个 Emoji
        </small>
      </div>
      <button class="picker-close" type="button" title="关闭" @click="emit('close')">
        <Icon name="close" :size="14" />
      </button>
    </div>

    <div class="picker-search">
      <Icon name="search" :size="14" />
      <input
        ref="searchInput"
        v-model="query"
        type="text"
        placeholder="搜索：开发、文件、网络、表情…"
      />
      <button v-if="query" type="button" @click="query = ''">清除</button>
    </div>

    <div class="picker-tabs">
      <button
        v-for="group in pickerGroups"
        :key="group.id"
        type="button"
        :class="{ on: !query && activeGroup === group.id }"
        @click="activeGroup = group.id"
      >
        {{ group.label }}
        <span>{{ group.icons.length }}</span>
      </button>
    </div>

    <div v-if="query" class="picker-result">
      “{{ query }}”的搜索结果 · {{ activeIcons.length }} 个
    </div>

    <div ref="scrollRef" class="picker-scroll">
      <VirtualCollection
        v-if="activeIcons.length"
        :items="activeIcons"
        :scroll-element="scrollRef"
        :columns="0"
        :min-column-width="38"
        :column-gap="4"
        :row-gap="4"
        :item-height="40"
        :overscan="4"
        :item-key="(item) => item.value"
      >
        <template #default="{ item }">
          <button
            class="icon-button"
            type="button"
            :class="[`is-${item.kind}`, { selected: isSelected(item) }]"
            :title="item.name"
            @click="choose(item)"
          >
            <img v-if="item.kind === 'svg'" :src="item.value" alt="" draggable="false" />
            <span v-else>{{ item.value }}</span>
          </button>
        </template>
      </VirtualCollection>
      <div v-else class="picker-empty">没有匹配的图标，换个关键词试试。</div>
    </div>

    <div class="picker-foot">
      <span>点击图标直接应用；内置 SVG 会以图标数据保存，也可以选择图片作图标。</span>
      <button type="button" @click="emit('close')">取消</button>
    </div>
  </div>
</template>

<style scoped>
.icon-picker {
  display: flex;
  flex-direction: column;
  width: min(600px, 94vw);
  height: min(500px, 86vh);
  min-height: 320px;
  overflow: hidden;
  border: 1px solid var(--border-strong);
  border-radius: 16px;
  background: var(--bg-elevated);
  box-shadow: 0 24px 60px rgba(0, 0, 0, 0.5);
}

.picker-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 12px;
  flex: none;
  padding: 12px 14px 10px;
}

.picker-title {
  display: block;
  color: var(--text);
  font-size: 14.5px;
  font-weight: 650;
}

.picker-head small {
  display: block;
  margin-top: 3px;
  color: var(--text-dim);
  font-size: 12.5px;
}

.picker-close {
  display: grid;
  place-items: center;
  width: 26px;
  height: 26px;
  flex-shrink: 0;
  border: 1px solid var(--border);
  border-radius: 8px;
  background: transparent;
  color: var(--text-muted);
  cursor: pointer;
}

.picker-close:hover {
  border-color: var(--accent-line);
  color: var(--accent);
}

.picker-search {
  display: flex;
  align-items: center;
  gap: 7px;
  flex: none;
  margin: 0 14px 10px;
  padding: 0 9px;
  height: 32px;
  border: 1px solid var(--border);
  border-radius: 8px;
  background: var(--surface);
  color: var(--text-dim);
}

.picker-search:focus-within {
  border-color: var(--accent-line);
  box-shadow: 0 0 0 3px var(--accent-soft);
}

.picker-search input {
  flex: 1;
  min-width: 0;
  height: 100%;
  border: 0;
  outline: none;
  background: transparent;
  color: var(--text);
  font: inherit;
  font-size: 13.5px;
}

.picker-search button {
  border: 0;
  background: transparent;
  color: var(--text-dim);
  font: inherit;
  font-size: 13px;
  cursor: pointer;
}

.picker-tabs {
  display: flex;
  flex-wrap: wrap;
  gap: 5px;
  flex: none;
  padding: 0 14px 10px;
}

.picker-tabs button {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  flex-shrink: 0;
  height: 26px;
  padding: 0 8px;
  border: 1px solid transparent;
  border-radius: 7px;
  background: transparent;
  color: var(--text-dim);
  font: inherit;
  font-size: 13px;
  cursor: pointer;
}

.picker-tabs button span {
  opacity: 0.55;
  font-size: 12px;
}

.picker-tabs button:hover {
  color: var(--text);
  background: var(--surface-hover);
}

.picker-tabs button.on {
  border-color: var(--accent-line);
  background: var(--accent-soft);
  color: var(--accent);
}

.picker-result {
  flex: none;
  padding: 0 14px 6px;
  color: var(--text-dim);
  font-size: 12.5px;
}

.picker-scroll {
  flex: 1 1 auto;
  min-height: 0;
  overflow-y: auto;
  padding: 8px 10px;
  border-top: 1px solid var(--border);
  border-bottom: 1px solid var(--border);
  overscroll-behavior: contain;
}

.icon-button {
  display: grid;
  place-items: center;
  width: 100%;
  height: 100%;
  padding: 0;
  border: 1px solid transparent;
  border-radius: 8px;
  background: transparent;
  font-family: "Segoe UI Emoji", "Apple Color Emoji", "Noto Color Emoji", sans-serif;
  font-size: 21px;
  line-height: 1;
  cursor: pointer;
}

.icon-button img {
  width: 26px;
  height: 26px;
  pointer-events: none;
}

.icon-button:hover {
  border-color: var(--border);
  background: var(--surface-hover);
}

.icon-button.selected {
  border-color: var(--accent-line);
  background: var(--accent-soft);
  box-shadow: 0 0 0 2px var(--accent-soft);
}

.picker-empty {
  display: grid;
  place-items: center;
  height: 100%;
  color: var(--text-dim);
  font-size: 13.5px;
}

.picker-foot {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  flex: none;
  padding: 8px 14px 10px;
}

.picker-foot span {
  color: var(--text-dim);
  font-size: 12.5px;
  line-height: 1.5;
}

.picker-foot button {
  height: 28px;
  padding: 0 11px;
  flex-shrink: 0;
  border: 1px solid var(--border);
  border-radius: 8px;
  background: transparent;
  color: var(--text-muted);
  font: inherit;
  font-size: 13px;
  cursor: pointer;
}

.picker-foot button:hover {
  border-color: var(--accent-line);
  color: var(--accent);
}
</style>
