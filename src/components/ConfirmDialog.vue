<script setup lang="ts">
import { library, state } from "@/store/library";
import Icon from "./Icon.vue";
</script>

<template>
  <Teleport to="body">
    <Transition name="confirm">
      <div
        v-if="state.confirm.visible"
        class="confirm-overlay"
        @click="library.cancelConfirm"
      >
        <div class="confirm-dialog" role="dialog" aria-modal="true" @click.stop>
          <div class="dialog-icon" :class="{ danger: state.confirm.danger }">
            <Icon :name="state.confirm.danger ? 'alert' : 'info'" :size="22" />
          </div>
          <h3>{{ state.confirm.title }}</h3>
          <p>{{ state.confirm.message }}</p>
          <div class="dialog-actions">
            <button type="button" class="cancel" @click="library.cancelConfirm">取消</button>
            <button
              type="button"
              class="confirm"
              :class="{ danger: state.confirm.danger }"
              @click="library.resolveConfirm"
            >
              {{ state.confirm.confirmText }}
            </button>
          </div>
        </div>
      </div>
    </Transition>
  </Teleport>
</template>

<style scoped>
.confirm-overlay {
  position: fixed;
  inset: 0;
  z-index: 100;
  display: grid;
  place-items: center;
  padding: 24px;
  background: rgba(4, 6, 9, 0.62);
  backdrop-filter: blur(8px);
}

.confirm-dialog {
  width: min(420px, 100%);
  padding: 24px;
  border: 1px solid var(--border-strong);
  border-radius: 20px;
  background:
    radial-gradient(circle at 50% 0%, rgba(255, 255, 255, 0.05), transparent 55%),
    #0d1117;
  box-shadow: 0 30px 80px rgba(0, 0, 0, 0.6);
}

.dialog-icon {
  display: grid;
  place-items: center;
  width: 44px;
  height: 44px;
  border-radius: 13px;
  background: rgba(94, 234, 212, 0.1);
  color: var(--accent);
}

.dialog-icon.danger {
  background: var(--danger-soft);
  color: var(--danger);
}

h3 {
  margin: 15px 0 0;
  font-size: 17px;
  font-weight: 650;
  letter-spacing: -0.01em;
}

p {
  margin: 8px 0 0;
  color: var(--text-muted);
  font-size: 14.5px;
  line-height: 1.75;
}

.dialog-actions {
  display: flex;
  justify-content: flex-end;
  gap: 9px;
  margin-top: 20px;
}

button {
  height: 36px;
  padding: 0 16px;
  border-radius: 9px;
  font: inherit;
  font-size: 14.5px;
  font-weight: 600;
  cursor: pointer;
}

.cancel {
  border: 1px solid var(--border-strong);
  background: transparent;
  color: var(--text-muted);
}

.cancel:hover {
  background: rgba(255, 255, 255, 0.05);
  color: var(--text);
}

.confirm {
  border: 0;
  background: linear-gradient(135deg, #5eead4, #22d3ee);
  color: #041012;
}

.confirm.danger {
  background: linear-gradient(135deg, #f87171, #ef4444);
  color: #2a0606;
}

.confirm:hover {
  filter: brightness(1.07);
}

.confirm-enter-active,
.confirm-leave-active {
  transition: opacity 180ms ease;
}

.confirm-enter-active .confirm-dialog,
.confirm-leave-active .confirm-dialog {
  transition: transform 220ms cubic-bezier(0.22, 1, 0.36, 1);
}

.confirm-enter-from,
.confirm-leave-to {
  opacity: 0;
}

.confirm-enter-from .confirm-dialog,
.confirm-leave-to .confirm-dialog {
  transform: translateY(10px) scale(0.98);
}
</style>
