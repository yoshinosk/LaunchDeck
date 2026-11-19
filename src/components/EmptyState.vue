<script setup lang="ts">
import { library, state, totalTools } from "@/store/library";
import Icon from "./Icon.vue";

const hasCategories = () => state.categories.length > 0;
</script>

<template>
  <div class="empty-state">
    <div class="visual" :class="{ compact: hasCategories() }">
      <span class="orbit orbit-a" />
      <span class="orbit orbit-b" />
      <span class="glyph">
        <Icon :name="hasCategories() ? 'search' : 'folder-plus'" :size="38" :stroke-width="1.5" />
      </span>
    </div>

    <template v-if="!hasCategories()">
      <h2>先建一个分类，再把工具收进来</h2>
      <p>
        分类可以手动添加文件、网址、系统命令、开始菜单应用和多项目，也可以直接关联一个文件夹，
        让 LaunchDeck 自动扫描并实时同步。
      </p>
      <div class="empty-actions">
        <button class="primary-action" type="button" @click="library.openCategoryDialog(null, null)">
          <Icon name="plus" :size="17" />
          新建分类
        </button>
        <button class="ghost-action" type="button" @click="library.addSource">
          关联一个文件夹
        </button>
      </div>
    </template>

    <template v-else>
      <h2>这个范围里还没有项目</h2>
      <p>
        当前工具库共有 {{ totalTools }} 个项目，但筛选或搜索没有结果。可以添加一个项目，
        或者换个关键词重新查找。
      </p>
      <div class="empty-actions">
        <button class="primary-action" type="button" @click="library.openAddItem()">
          <Icon name="plus" :size="17" />
          添加项目
        </button>
        <button class="ghost-action" type="button" @click="library.addSource">
          关联文件夹
        </button>
        <button class="ghost-action" type="button" @click="library.scanAll">
          <Icon name="refresh" :size="16" />
          重新扫描
        </button>
      </div>
    </template>
  </div>
</template>

<style scoped>
.empty-state {
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  min-height: 100%;
  padding: 40px 24px 60px;
  text-align: center;
}

.visual {
  position: relative;
  display: grid;
  place-items: center;
  width: 148px;
  height: 148px;
  margin-bottom: 26px;
}

.visual.compact {
  width: 118px;
  height: 118px;
  margin-bottom: 18px;
}

.glyph {
  display: grid;
  place-items: center;
  width: 74px;
  height: 74px;
  border: 1px solid var(--accent-line);
  border-radius: 26px;
  background:
    radial-gradient(circle at 35% 20%, var(--accent-soft), transparent 65%),
    var(--surface);
  color: var(--accent);
  box-shadow: 0 20px 50px var(--accent-soft);
}

.visual.compact .glyph {
  width: 62px;
  height: 62px;
  border-radius: 22px;
}

.orbit {
  position: absolute;
  border: 1px solid var(--accent-soft);
  border-radius: 50%;
}

.orbit-a {
  inset: 10px;
  animation: pulse 4s ease-in-out infinite;
}

.orbit-b {
  inset: 0;
  border-color: rgba(251, 191, 36, 0.07);
  animation: pulse 4s ease-in-out 1s infinite;
}

h2 {
  margin: 0;
  font-size: 22px;
  font-weight: 650;
  letter-spacing: -0.02em;
  text-shadow: var(--text-shadow);
}

p {
  max-width: 540px;
  margin: 10px 0 0;
  color: var(--text-muted);
  font-size: 12.5px;
  line-height: 1.8;
}

.primary-action,
.ghost-action {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  height: 40px;
  margin-top: 22px;
  padding: 0 18px;
  border-radius: 11px;
  font: inherit;
  font-size: 12.5px;
  font-weight: 600;
  cursor: pointer;
}

.primary-action {
  border: 0;
  background: linear-gradient(135deg, var(--accent), var(--accent-strong));
  color: #041012;
  box-shadow: 0 12px 30px var(--accent-soft);
}

.primary-action:hover {
  filter: brightness(1.06);
}

.empty-actions {
  display: flex;
  flex-wrap: wrap;
  justify-content: center;
  gap: 10px;
}

.ghost-action {
  border: 1px solid var(--border-strong);
  background: var(--surface);
  color: var(--text-muted);
}

.ghost-action:hover {
  color: var(--text);
  background: var(--surface-hover);
}
</style>
