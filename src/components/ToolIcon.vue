<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, watch } from "vue";
import type { Item } from "@/api/types";
import { requestItemIcon } from "@/composables/useToolIcon";
import { initialOf } from "@/utils/format";

const props = withDefaults(defineProps<{ item: Item; size?: number }>(), {
  size: 52,
});

const icon = ref<string | null>(null);
let cancelIconRequest: (() => void) | null = null;

function load() {
  cancelIconRequest?.();
  cancelIconRequest = requestItemIcon(
    props.item.id,
    props.item.modifiedAt,
    props.item.icon,
    (url) => {
      icon.value = url;
    },
  );
}

// 列表已经做过窗口化渲染，这里只需要给真正挂载的卡片取图。
// 去掉每张卡一个 IntersectionObserver，避免长列表产生大量观察器。
onMounted(load);
onBeforeUnmount(() => cancelIconRequest?.());

watch(
  () => [props.item.id, props.item.modifiedAt, props.item.icon],
  () => {
    icon.value = null;
    load();
  },
);
</script>

<template>
  <div
    class="tool-icon"
    :class="{ emoji: icon && !icon.startsWith('data:') }"
    :style="{ width: `${size}px`, height: `${size}px` }"
  >
    <img
      v-if="icon && icon.startsWith('data:')"
      :src="icon"
      alt=""
      draggable="false"
      decoding="async"
    />
    <span v-else-if="icon" class="emoji-glyph">{{ icon }}</span>
    <span v-else class="fallback">{{ initialOf(item.name) }}</span>
  </div>
</template>

<style scoped>
.tool-icon {
  position: relative;
  display: grid;
  place-items: center;
  flex-shrink: 0;
  border-radius: calc(var(--radius-md) - 2px);
  border: 1px solid rgba(255, 255, 255, 0.06);
  background:
    radial-gradient(circle at 30% 15%, var(--accent-soft), transparent 62%),
    linear-gradient(160deg, rgba(255, 255, 255, 0.055), rgba(255, 255, 255, 0.02));
  overflow: hidden;
}

.tool-icon.emoji {
  background:
    radial-gradient(circle at 30% 15%, var(--accent-soft), transparent 62%),
    var(--surface);
}

.tool-icon img {
  width: 72%;
  height: 72%;
  object-fit: contain;
  image-rendering: auto;
}

.emoji-glyph {
  font-size: 1.55em;
  line-height: 1;
}

.fallback {
  font-size: 0.9em;
  font-weight: 700;
  letter-spacing: 0.02em;
  color: rgba(233, 239, 247, 0.82);
}
</style>
