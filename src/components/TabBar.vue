<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { useSessions, type Session } from '@/stores/sessions'

const emit = defineEmits<{
  (e: 'close', id: string): void
  (e: 'command', cmd: string): void
  (e: 'new', cmd: string): void
}>()

const { t } = useI18n()
const sessions = useSessions()

const kindIcon: Record<string, string> = {
  home: 'HomeFilled',
  text: 'Document',
  folder: 'Folder',
  hex: 'Grid',
  image: 'Picture',
  table: 'Tickets',
  merge: 'Share'
}

const items = computed(() => sessions.items)

function label(s: Session) {
  if (s.kind === 'home') return t('home.tab')
  return s.title || (t(`home.${s.kind}`) as string)
}
</script>

<template>
  <div class="tabbar">
    <div
      v-for="s in items"
      :key="s.id"
      class="tab"
      :class="{ active: s.id === sessions.activeId }"
      :title="s.left || s.center || label(s)"
      @mousedown.left="sessions.select(s.id)"
      @mousedown.middle.prevent="emit('close', s.id)"
    >
      <el-icon :size="13" class="tab-ico"><component :is="kindIcon[s.kind] || 'Document'" /></el-icon>
      <span class="tab-title">{{ label(s) }}</span>
      <span v-if="s.dirty" class="tab-dot" />
      <button class="tab-close" @click.stop="emit('close', s.id)">
        <el-icon :size="11"><Close /></el-icon>
      </button>
    </div>

    <button class="tab-add" :title="t('menu.newText')" @click="emit('new', 'new-text')">
      <el-icon :size="14"><Plus /></el-icon>
    </button>
  </div>
</template>

<style scoped>
.tab-ico {
  color: var(--text-3);
  flex: 0 0 auto;
}
.tab.active .tab-ico {
  color: var(--accent);
}
</style>
