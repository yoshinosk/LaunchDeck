<script setup lang="ts">
import { computed, onBeforeUnmount, ref } from "vue";
import { api } from "@/api";

const props = withDefaults(
  defineProps<{
    modelValue: string;
    placeholder?: string;
    disabled?: boolean;
  }>(),
  {
    placeholder: "点击后按下快捷键",
    disabled: false,
  },
);

const emit = defineEmits<{ "update:modelValue": [value: string] }>();

const recording = ref(false);
const pressedModifiers = ref<string[]>([]);
const hint = ref("");
const rootRef = ref<HTMLElement | null>(null);

let hintTimer: number | undefined;

const nativeReady = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

/**
 * 进入/退出录制时通知后端：录制期间先撤掉全局热键，
 * 否则按到当前已生效的组合会直接触发功能而不是被录下来。
 */
function setNativeCapture(active: boolean) {
  if (!nativeReady) return;
  void api.setShortcutCapture(active).catch(() => {});
}

function showHint(text: string) {
  hint.value = text;
  if (hintTimer !== undefined) window.clearTimeout(hintTimer);
  hintTimer = window.setTimeout(() => {
    hint.value = "";
    hintTimer = undefined;
  }, 2200);
}

function clearHint() {
  hint.value = "";
  if (hintTimer !== undefined) {
    window.clearTimeout(hintTimer);
    hintTimer = undefined;
  }
}

const modifierOrder = ["Ctrl", "Alt", "Shift", "Super"];

function pretty(raw: string): string {
  if (!raw) return "";
  return raw
    .split("+")
    .filter(Boolean)
    .map((part) => {
      const token = part.trim();
      if (/^key[a-z]$/i.test(token)) return token.slice(3).toUpperCase();
      if (/^digit[0-9]$/i.test(token)) return token.slice(5);
      if (/^numpad([0-9])$/i.test(token)) return `Num${token.slice(6)}`;
      if (token.toLowerCase() === "control") return "Ctrl";
      if (token.toLowerCase() === "super" || token.toLowerCase() === "meta") return "Win";
      if (token.toLowerCase() === "arrowup") return "Up";
      if (token.toLowerCase() === "arrowdown") return "Down";
      if (token.toLowerCase() === "arrowleft") return "Left";
      if (token.toLowerCase() === "arrowright") return "Right";
      return token;
    })
    .join(" + ");
}

const display = computed(() => {
  if (recording.value) {
    if (hint.value) return hint.value;
    if (pressedModifiers.value.length === 0) return "请按下组合键…";
    return `${pressedModifiers.value.map((part) => (part === "Super" ? "Win" : part)).join(" + ")} + …`;
  }
  return pretty(props.modelValue) || props.placeholder;
});

const hasValue = computed(() => props.modelValue.trim().length > 0);

function modifierList(event: KeyboardEvent): string[] {
  const list: string[] = [];
  if (event.ctrlKey) list.push("Ctrl");
  if (event.altKey) list.push("Alt");
  if (event.shiftKey) list.push("Shift");
  if (event.metaKey) list.push("Super");
  return modifierOrder.filter((part) => list.includes(part));
}

function isModifierKey(event: KeyboardEvent): boolean {
  return ["Control", "Alt", "Shift", "Meta"].includes(event.key);
}

function normalizeMainKey(code: string, key: string): string | null {
  if (/^Key[A-Z]$/.test(code)) return code.slice(3);
  if (/^Digit[0-9]$/.test(code)) return code.slice(5);
  if (/^Numpad[0-9]$/.test(code)) return `Num${code.slice(6)}`;
  if (/^F[1-9][0-9]?$/.test(code)) return code;
  // 部分环境（旧版 WebView、输入法拦截时）拿不到 code，用 key 兜底。
  if (key === " " || key === "Spacebar") return "Space";

  const named: Record<string, string> = {
    Space: "Space",
    Enter: "Enter",
    Tab: "Tab",
    Backspace: "Backspace",
    Delete: "Delete",
    Home: "Home",
    End: "End",
    PageUp: "PageUp",
    PageDown: "PageDown",
    Insert: "Insert",
    PrintScreen: "PrintScreen",
    ArrowUp: "Up",
    ArrowDown: "Down",
    ArrowLeft: "Left",
    ArrowRight: "Right",
    Minus: "Minus",
    Equal: "Equal",
    Comma: "Comma",
    Period: "Period",
    Slash: "Slash",
    Semicolon: "Semicolon",
    Quote: "Quote",
    Backquote: "Backquote",
    BracketLeft: "BracketLeft",
    BracketRight: "BracketRight",
    Backslash: "Backslash",
    NumpadEnter: "NumEnter",
    NumpadAdd: "NumAdd",
    NumpadSubtract: "NumSubtract",
    NumpadMultiply: "NumMultiply",
    NumpadDivide: "NumDivide",
    NumpadDecimal: "NumDecimal",
    NumpadEqual: "NumEqual",
  };
  if (named[code]) return named[code];

  if (/^[A-Za-z0-9]$/.test(key)) return key.toUpperCase();
  return null;
}

function startRecording() {
  if (props.disabled) return;
  clearHint();
  recording.value = true;
  pressedModifiers.value = [];
  rootRef.value?.focus();
  setNativeCapture(true);
}

function stopRecording() {
  const wasRecording = recording.value;
  recording.value = false;
  pressedModifiers.value = [];
  clearHint();
  if (wasRecording) setNativeCapture(false);
}

function clearShortcut() {
  stopRecording();
  emit("update:modelValue", "");
}

function onKeydown(event: KeyboardEvent) {
  if (!recording.value) return;
  event.preventDefault();
  event.stopPropagation();
  if (event.repeat) return;

  if (event.key === "Escape") {
    stopRecording();
    return;
  }

  const noModifier = !event.ctrlKey && !event.altKey && !event.shiftKey && !event.metaKey;
  if (noModifier && (event.key === "Backspace" || event.key === "Delete")) {
    clearShortcut();
    return;
  }

  if (isModifierKey(event)) {
    pressedModifiers.value = modifierList(event);
    return;
  }

  const mainKey = normalizeMainKey(event.code, event.key);
  if (!mainKey) return;

  // 没有 Ctrl / Alt / Win 的组合一旦注册成全局热键，会把整个系统里的这个按键抢走
  // （比如单独的 Space、A），只放行 F1–F24 这类功能键单独使用。
  if (!event.ctrlKey && !event.altKey && !event.metaKey && !/^F[1-9][0-9]?$/.test(mainKey)) {
    showHint("请同时按住 Ctrl / Alt / Win 之一");
    return;
  }

  const modifiers = modifierList(event);
  const parts = [...modifiers, mainKey];
  emit("update:modelValue", parts.join("+"));
  stopRecording();
}

function onKeyup(event: KeyboardEvent) {
  if (!recording.value) return;
  if (isModifierKey(event)) pressedModifiers.value = modifierList(event);
}

// Alt+Space 会被 WebView2 当成系统组合键吞掉，页面收不到 Space 的 keydown。
// 后端在拦系统菜单时会额外发这个事件，录制中直接采用它。
let unlistenCaptured: (() => void) | null = null;
let disposed = false;

if (nativeReady) {
  api
    .onShortcutCaptured((shortcut) => {
      if (!recording.value) return;
      const value = (shortcut ?? "").trim();
      if (!value) return;
      emit("update:modelValue", value);
      stopRecording();
    })
    .then((unlisten) => {
      if (disposed) unlisten();
      else unlistenCaptured = unlisten;
    })
    .catch(() => {});
}

function onBlur() {
  if (recording.value) stopRecording();
}

function onWindowBlur() {
  if (recording.value) stopRecording();
}

if (typeof window !== "undefined") {
  window.addEventListener("blur", onWindowBlur);
}

onBeforeUnmount(() => {
  disposed = true;
  unlistenCaptured?.();
  if (recording.value) stopRecording();
  if (typeof window !== "undefined") window.removeEventListener("blur", onWindowBlur);
  clearHint();
});
</script>

<template>
  <div
    ref="rootRef"
    class="shortcut-input"
    :class="{ recording, disabled, empty: !hasValue && !recording }"
    tabindex="0"
    role="button"
    :aria-label="display"
    :title="recording ? '按下组合键；Esc 取消，Backspace / Delete 清空' : '点击后直接按下想使用的组合键'"
    @click="startRecording"
    @keydown="onKeydown"
    @keyup="onKeyup"
    @blur="onBlur"
  >
    <span class="shortcut-value">{{ display }}</span>
    <button
      v-if="hasValue && !recording && !disabled"
      class="shortcut-clear"
      type="button"
      title="清空快捷键"
      aria-label="清空快捷键"
      @click.stop="clearShortcut"
    >
      ×
    </button>
    <span v-else-if="recording" class="shortcut-dot" aria-hidden="true" />
  </div>
</template>

<style scoped>
.shortcut-input {
  display: flex;
  align-items: center;
  gap: 8px;
  height: 34px;
  box-sizing: border-box;
  padding: 0 8px 0 9px;
  border: 1px solid var(--border);
  border-radius: 8px;
  outline: none;
  background: var(--bg-elevated);
  color: var(--text);
  font-size: 13.5px;
  cursor: pointer;
  transition: border-color 140ms ease, box-shadow 140ms ease, background 140ms ease;
}

.shortcut-input:hover {
  border-color: var(--accent-line);
}

.shortcut-input:focus-visible,
.shortcut-input.recording {
  border-color: var(--accent);
  box-shadow: 0 0 0 2px var(--accent-soft);
}

.shortcut-input.empty {
  color: var(--text-dim);
}

.shortcut-input.disabled {
  cursor: not-allowed;
  opacity: 0.55;
}

.shortcut-value {
  overflow: hidden;
  flex: 1;
  min-width: 0;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.shortcut-input.recording .shortcut-value {
  color: var(--accent);
  font-weight: 600;
}

.shortcut-clear {
  display: grid;
  place-items: center;
  width: 20px;
  height: 20px;
  flex-shrink: 0;
  padding: 0;
  border: 1px solid transparent;
  border-radius: 5px;
  background: transparent;
  color: var(--text-dim);
  font: inherit;
  font-size: 15px;
  line-height: 1;
  cursor: pointer;
}

.shortcut-clear:hover {
  border-color: var(--border);
  color: var(--text);
  background: var(--surface-hover);
}

.shortcut-dot {
  width: 6px;
  height: 6px;
  flex-shrink: 0;
  border-radius: 50%;
  background: var(--accent);
  animation: shortcut-pulse 1.2s ease-in-out infinite;
}

@keyframes shortcut-pulse {
  0%,
  100% {
    opacity: 0.35;
  }
  50% {
    opacity: 1;
  }
}
</style>
