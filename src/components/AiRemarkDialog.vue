<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { library, state } from "@/store/library";
import Icon from "./Icon.vue";

const mode = ref<"incremental" | "full">("incremental");

// 每次重新打开都回到最安全的增量模式，避免上次选了全量后误覆盖。
watch(
  () => state.aiRemarkVisible,
  (visible) => {
    if (visible) mode.value = "incremental";
  },
);

const visible = computed(() => state.aiRemarkVisible);
const running = computed(() => state.aiRemarking);
const summary = computed(() => state.aiRemarkSummary);
const progress = computed(() => state.aiRemarkProgress);
const scopeLabel = computed(() => {
  const scope = state.aiRemarkScope;
  if (scope.categoryName) return `分类「${scope.categoryName}」`;
  if (scope.favoritesOnly) return "收藏视图";
  if (scope.recentOnly) return "最近使用视图";
  return "全部工具";
});
const progressPercent = computed(() => {
  const value = progress.value;
  if (!value || value.total <= 0) return 0;
  return Math.min(100, Math.round((value.done / value.total) * 100));
});

function start() {
  void library.startAiRemark(mode.value);
}

function cancel() {
  void library.cancelAiRemark();
}

function close() {
  library.closeAiRemark();
}

function backToSetup() {
  state.aiRemarkSummary = null;
  state.aiRemarkError = "";
  state.aiRemarkProgress = null;
}
</script>

<template>
  <Teleport to="body">
    <div v-if="visible" class="backdrop" @mousedown.self="close">
      <div class="panel">
        <header class="header">
          <div class="title">
            <span class="title-icon"><Icon name="spark" :size="18" /></span>
            <div>
              <h2>AI 一键备注</h2>
              <p>范围：{{ scopeLabel }} · 每个程序生成一句中文用途备注</p>
            </div>
          </div>
          <button
            class="icon-button"
            type="button"
            :disabled="running"
            @click="close"
          >
            ×
          </button>
        </header>

        <div v-if="summary" class="result">
          <div class="result-icon">✓</div>
          <h3>
            {{
              summary.total === 0
                ? "不需要生成备注"
                : `已生成 ${summary.generated} 个备注`
            }}
          </h3>
          <p v-if="summary.total === 0">
            {{ summary.errors[0] ?? "当前范围内没有可处理的工具" }}
          </p>
          <p v-else>
            更新 {{ summary.updated }} 条记录 · 跳过 {{ summary.skipped }} · 失败
            {{ summary.failed }} · 调用 {{ summary.calls }} 次
          </p>
          <p v-if="summary.cancelled" class="warning">
            已取消；已经生成的备注仍已写入。
          </p>
          <div
            v-if="summary.errors.length && summary.total > 0"
            class="errors"
          >
            <span v-for="error in summary.errors.slice(0, 6)" :key="error">
              {{ error }}
            </span>
          </div>
          <div class="result-actions">
            <button class="ghost" type="button" @click="backToSetup">
              再生成一次
            </button>
            <button class="primary" type="button" @click="close">完成</button>
          </div>
        </div>

        <div v-else-if="running" class="loading">
          <div class="spinner" />
          <h3>正在生成备注</h3>
          <p v-if="progress">
            已处理 {{ progress.done }} / {{ progress.total }} 个程序 · 成功
            {{ progress.generated ?? 0 }} · 失败 {{ progress.failed ?? 0 }}
          </p>
          <p v-else>正在读取工具信息…</p>
          <div class="bar">
            <span :style="{ width: `${progressPercent}%` }" />
          </div>
          <button class="ghost" type="button" @click="cancel">取消备注</button>
        </div>

        <div v-else-if="state.aiRemarkError" class="empty">
          <h3>没有生成备注</h3>
          <p>{{ state.aiRemarkError }}</p>
          <div class="result-actions">
            <button class="ghost" type="button" @click="backToSetup">
              返回选项
            </button>
            <button class="primary" type="button" @click="close">关闭</button>
          </div>
        </div>

        <div v-else class="setup">
          <div class="setup-intro">
            <h3>先选择怎么备注</h3>
            <p>
              备注会写入同一程序的所有分类副本；原记录、分类位置和磁盘文件都不会改变。
            </p>
          </div>

          <section class="setup-section">
            <h4>处理范围</h4>
            <div class="range-row">
              <label :class="{ active: mode === 'incremental' }">
                <input v-model="mode" type="radio" value="incremental" />
                增量补充
                <span>只处理还没有备注的项目，已有备注保持不动</span>
              </label>
              <label :class="{ active: mode === 'full' }">
                <input v-model="mode" type="radio" value="full" />
                全量重写
                <span>为范围内所有项目重新生成，已有备注会被覆盖</span>
              </label>
            </div>
            <p v-if="mode === 'full'" class="warning">
              全量模式会覆盖你手写过的备注，本次不提供撤销。确认后才会开始。
            </p>
            <p class="setup-hint">
              每批最多 20 个程序，失败会自动拆批重试；备注会按当前范围归并，同一程序只生成一次。
            </p>
            <p class="setup-hint">
              内置「已安装程序」记录不能单独编辑，但批量备注会写入共享备注；同一程序在普通分类里有副本时优先通过副本写入。
            </p>
          </section>

          <footer class="setup-footer">
            <span />
            <div class="footer-actions">
              <button class="ghost" type="button" @click="close">取消</button>
              <button class="primary" type="button" @click="start">
                开始生成备注
              </button>
            </div>
          </footer>
        </div>
      </div>
    </div>
  </Teleport>
</template>

<style scoped>
.backdrop {
  position: fixed;
  inset: 0;
  z-index: 120;
  display: grid;
  place-items: center;
  padding: 24px;
  background: rgba(4, 8, 16, 0.72);
  backdrop-filter: blur(10px);
}

.panel {
  width: min(560px, 94vw);
  max-height: 86vh;
  display: flex;
  flex-direction: column;
  overflow: hidden;
  border: 1px solid var(--border);
  border-radius: 18px;
  background: var(--panel);
  box-shadow: 0 24px 80px rgba(0, 0, 0, 0.45);
}

.header {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 16px;
  padding: 18px 20px 14px;
  border-bottom: 1px solid var(--border);
}

.title {
  display: flex;
  gap: 11px;
}

.title-icon {
  display: grid;
  place-items: center;
  width: 36px;
  height: 36px;
  border-radius: 10px;
  background: var(--accent-soft);
  color: var(--accent);
  flex-shrink: 0;
}

h2 {
  margin: 0;
  font-size: 17px;
}

.title p {
  margin: 3px 0 0;
  color: var(--text-dim);
  font-size: 13.5px;
}

.icon-button {
  width: 28px;
  height: 28px;
  border-radius: 8px;
  background: var(--surface);
  color: var(--text-muted);
  font-size: 18px;
  line-height: 1;
}

.icon-button:hover:not(:disabled) {
  background: var(--surface-hover);
  color: var(--text);
}

.icon-button:disabled {
  background: transparent;
  color: var(--text-muted);
  cursor: not-allowed;
}

.setup {
  flex: 1;
  min-height: 0;
  overflow: auto;
  padding: 18px 20px;
}

.setup-intro h3 {
  margin: 0 0 4px;
  font-size: 15px;
}

.setup-intro p {
  margin: 0;
  color: var(--text-muted);
  font-size: 13.5px;
  line-height: 1.5;
}

.setup-section {
  margin-top: 14px;
  padding: 12px;
  border: 1px solid var(--border);
  border-radius: 12px;
  background: var(--surface);
}

.setup-section h4 {
  margin: 0 0 9px;
  color: var(--text);
  font-size: 14.5px;
}

.range-row {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 8px;
}

.range-row label {
  display: grid;
  grid-template-columns: auto 1fr;
  gap: 7px;
  align-items: start;
  padding: 9px 10px;
  border: 1px solid var(--border);
  border-radius: 9px;
  color: var(--text);
  font-size: 14.5px;
  cursor: pointer;
}

.range-row label span {
  grid-column: 2;
  color: var(--text-muted);
  font-size: 13px;
  line-height: 1.4;
}

.range-row label.active {
  border-color: var(--accent);
  background: var(--accent-soft);
}

.range-row input {
  margin: 1px 0 0;
  accent-color: var(--accent);
}

.warning {
  margin: 10px 0 0;
  padding: 8px 10px;
  border: 1px solid rgba(251, 191, 36, 0.28);
  border-radius: 9px;
  background: rgba(251, 191, 36, 0.08);
  color: #fde68a;
  font-size: 13.5px;
  line-height: 1.5;
}

.setup-hint {
  margin: 10px 0 0;
  color: var(--text-dim);
  font-size: 13px;
  line-height: 1.5;
}

.setup-footer {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  margin-top: 16px;
}

.footer-actions,
.result-actions {
  display: flex;
  gap: 8px;
}

.primary,
.ghost {
  padding: 8px 14px;
  border-radius: 9px;
  font-size: 14.5px;
}

.primary {
  border: 1px solid var(--accent);
  background: var(--accent);
  color: #06121a;
  font-weight: 650;
}

.primary:disabled {
  border-color: rgba(94, 234, 212, 0.35);
  background: rgba(94, 234, 212, 0.28);
  color: #c7fff6;
  opacity: 1;
  cursor: not-allowed;
}

.ghost {
  border: 1px solid var(--border);
  background: var(--surface);
  color: var(--text-muted);
}

.ghost:hover {
  border-color: var(--border-strong);
  background: var(--surface-hover);
  color: var(--text);
}

.loading,
.empty,
.result {
  display: grid;
  place-items: center;
  gap: 10px;
  padding: 48px 24px;
  text-align: center;
}

.loading h3,
.empty h3,
.result h3 {
  margin: 0;
  font-size: 15px;
}

.loading p,
.empty p,
.result p {
  margin: 0;
  color: var(--text-dim);
  font-size: 13.5px;
}

.spinner {
  width: 28px;
  height: 28px;
  border: 2px solid var(--border);
  border-top-color: var(--accent);
  border-radius: 50%;
  animation: spin 0.8s linear infinite;
}

@keyframes spin {
  to {
    transform: rotate(360deg);
  }
}

.bar {
  width: min(320px, 80%);
  height: 6px;
  overflow: hidden;
  border-radius: 999px;
  background: var(--surface);
}

.bar span {
  display: block;
  height: 100%;
  border-radius: inherit;
  background: var(--accent);
  transition: width 180ms ease;
}

.result-icon {
  display: grid;
  place-items: center;
  width: 44px;
  height: 44px;
  border-radius: 50%;
  background: var(--accent-soft);
  color: var(--accent);
  font-size: 22px;
}

.errors {
  display: grid;
  gap: 4px;
  width: 100%;
  max-width: 460px;
  padding: 8px 10px;
  border: 1px solid rgba(248, 113, 113, 0.3);
  border-radius: 9px;
  background: rgba(248, 113, 113, 0.08);
  color: #fca5a5;
  font-size: 13px;
  text-align: left;
}

@media (max-width: 720px) {
  .range-row {
    grid-template-columns: 1fr;
  }

  .setup-footer {
    align-items: stretch;
    flex-direction: column;
  }

  .footer-actions {
    justify-content: flex-end;
  }
}
</style>
