<script setup lang="ts">
withDefaults(
  defineProps<{
    name: string;
    size?: number;
    strokeWidth?: number;
    filled?: boolean;
  }>(),
  {
    size: 18,
    strokeWidth: 1.8,
    filled: false,
  },
);
</script>

<template>
  <svg
    class="icon"
    :width="size"
    :height="size"
    viewBox="0 0 24 24"
    fill="none"
    stroke="currentColor"
    :stroke-width="strokeWidth"
    stroke-linecap="round"
    stroke-linejoin="round"
    aria-hidden="true"
  >
    <template v-if="name === 'search'">
      <circle cx="11" cy="11" r="7" />
      <path d="m20 20-3.6-3.6" />
    </template>

    <template v-else-if="name === 'plus'">
      <path d="M12 5v14M5 12h14" />
    </template>

    <template v-else-if="name === 'refresh'">
      <path d="M21 12a9 9 0 0 1-9 9 9 9 0 0 1-6.4-2.6" />
      <path d="M3 12a9 9 0 0 1 9-9 9 9 0 0 1 6.4 2.6" />
      <path d="M3 4v5h5M21 20v-5h-5" />
    </template>

    <template v-else-if="name === 'grid'">
      <rect x="3.5" y="3.5" width="7" height="7" rx="2" />
      <rect x="13.5" y="3.5" width="7" height="7" rx="2" />
      <rect x="3.5" y="13.5" width="7" height="7" rx="2" />
      <rect x="13.5" y="13.5" width="7" height="7" rx="2" />
    </template>

    <template v-else-if="name === 'list'">
      <path d="M9 6h11M9 12h11M9 18h11" />
      <circle cx="4.5" cy="6" r="1.2" fill="currentColor" stroke="none" />
      <circle cx="4.5" cy="12" r="1.2" fill="currentColor" stroke="none" />
      <circle cx="4.5" cy="18" r="1.2" fill="currentColor" stroke="none" />
    </template>

    <template v-else-if="name === 'folder'">
      <path d="M3.5 7.5a2 2 0 0 1 2-2h4l2 2h7a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2z" />
    </template>

    <template v-else-if="name === 'folder-plus'">
      <path d="M3.5 7.5a2 2 0 0 1 2-2h4l2 2h7a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2z" />
      <path d="M12 11v6M9 14h6" />
    </template>

    <template v-else-if="name === 'play'">
      <path
        d="M8 5.4v13.2a.6.6 0 0 0 .9.5l10.4-6.6a.6.6 0 0 0 0-1L8.9 4.9a.6.6 0 0 0-.9.5z"
        :fill="filled ? 'currentColor' : 'none'"
      />
    </template>

    <template v-else-if="name === 'star'">
      <path
        d="m12 3.6 2.6 5.3 5.8.9-4.2 4.1 1 5.8L12 16.9 6.8 19.7l1-5.8-4.2-4.1 5.8-.9z"
        :fill="filled ? 'currentColor' : 'none'"
      />
    </template>

    <template v-else-if="name === 'more'">
      <circle cx="5" cy="12" r="1.5" fill="currentColor" stroke="none" />
      <circle cx="12" cy="12" r="1.5" fill="currentColor" stroke="none" />
      <circle cx="19" cy="12" r="1.5" fill="currentColor" stroke="none" />
    </template>

    <template v-else-if="name === 'edit'">
      <path d="M4 20h4.2L19 9.2a2.1 2.1 0 0 0-3-3L5.2 17z" />
      <path d="m14.5 6.5 3 3" />
    </template>

    <template v-else-if="name === 'gear'">
      <circle cx="12" cy="12" r="3.4" />
      <path d="M12 3.6v2M12 18.4v2M3.6 12h2M18.4 12h2M6.1 6.1l1.4 1.4M16.5 16.5l1.4 1.4M17.9 6.1l-1.4 1.4M7.5 16.5l-1.4 1.4" />
      <circle cx="12" cy="12" r="8.5" stroke-dasharray="1.6 3.2" />
    </template>

    <template v-else-if="name === 'settings'">
      <circle cx="12" cy="12" r="3.2" />
      <path d="M12 3.5v2M12 18.5v2M3.5 12h2M18.5 12h2M6 6l1.4 1.4M16.6 16.6 18 18M18 6l-1.4 1.4M7.4 16.6 6 18" />
    </template>

    <template v-else-if="name === 'sliders'">
      <path d="M4 7h16M4 12h16M4 17h16" />
      <circle cx="9" cy="7" r="2" fill="var(--bg)" />
      <circle cx="15" cy="12" r="2" fill="var(--bg)" />
      <circle cx="11" cy="17" r="2" fill="var(--bg)" />
    </template>

    <template v-else-if="name === 'tag'">
      <path d="M4 5.5V11l8.5 8.5a1.5 1.5 0 0 0 2.1 0l4.9-4.9a1.5 1.5 0 0 0 0-2.1L11 4H4z" />
      <circle cx="8" cy="8" r="1.3" fill="currentColor" stroke="none" />
    </template>

    <template v-else-if="name === 'chevron-up'">
      <path d="m6 15 6-6 6 6" />
    </template>

    <template v-else-if="name === 'download'">
      <path d="M12 4v10M8 10l4 4 4-4" />
      <path d="M5 18h14" />
    </template>

    <template v-else-if="name === 'upload'">
      <path d="M12 14V4M8 8l4-4 4 4" />
      <path d="M5 18h14" />
    </template>

    <template v-else-if="name === 'external'">
      <path d="M14 3.5h6.5V10M20.5 3.5 12 12" />
      <path d="M19 13.5v5a2 2 0 0 1-2 2H5.5a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2h5" />
    </template>

    <template v-else-if="name === 'copy'">
      <rect x="9" y="9" width="11" height="11" rx="2.5" />
      <path d="M5.5 15H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h8a2 2 0 0 1 2 2v.5" />
    </template>

    <template v-else-if="name === 'trash'">
      <path d="M4 7h16M9.5 7V4.8h5v2.2M6.5 7l.9 12.2h9.2L17.5 7" />
      <path d="M10 11v5M14 11v5" />
    </template>

    <template v-else-if="name === 'close'">
      <path d="m6 6 12 12M18 6 6 18" />
    </template>

    <template v-else-if="name === 'minimize'">
      <path d="M5 12h14" />
    </template>

    <template v-else-if="name === 'maximize'">
      <rect x="5" y="5" width="14" height="14" rx="1.5" />
    </template>

    <template v-else-if="name === 'restore'">
      <rect x="8" y="8" width="11" height="11" rx="1.5" />
      <path d="M5 16V6.5a1.5 1.5 0 0 1 1.5-1.5H16" />
    </template>

    <template v-else-if="name === 'chevron-down'">
      <path d="m6 9 6 6 6-6" />
    </template>

    <template v-else-if="name === 'chevron-right'">
      <path d="m9 6 6 6-6 6" />
    </template>

    <template v-else-if="name === 'spark'">
      <path
        d="M12 3.5 13.7 8.3 18.5 10 13.7 11.7 12 16.5 10.3 11.7 5.5 10 10.3 8.3z"
        :fill="filled ? 'currentColor' : 'none'"
      />
    </template>

    <template v-else-if="name === 'clock'">
      <circle cx="12" cy="12" r="8" />
      <path d="M12 7.5V12l3 2" />
    </template>

    <template v-else-if="name === 'check'">
      <path d="m5 12 4.2 4.2L19 6.5" />
    </template>

    <template v-else-if="name === 'select'">
      <rect x="3.5" y="3.5" width="17" height="17" rx="3.2" />
      <path d="m7.5 12 3.1 3.1 6-6.1" />
    </template>

    <template v-else-if="name === 'alert'">
      <path d="M12 4 3.5 19h17z" />
      <path d="M12 9v4M12 16h.01" />
    </template>

    <template v-else-if="name === 'info'">
      <circle cx="12" cy="12" r="8.5" />
      <path d="M12 11v5M12 8h.01" />
    </template>

    <template v-else>
      <circle cx="12" cy="12" r="8.5" />
    </template>
  </svg>
</template>

<style scoped>
.icon {
  display: block;
  flex-shrink: 0;
}
</style>
