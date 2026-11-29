<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { useSessions } from '@/stores/sessions'
import { useStatus } from '@/stores/status'
import { useSettings } from '@/stores/settings'

const { t } = useI18n()
const sessions = useSessions()
const status = useStatus()
const settings = useSettings()

const info = computed(() => (sessions.activeId ? status.for(sessions.activeId) : {}))
</script>

<template>
  <footer class="statusbar">
    <span class="sb-item">
      <el-icon :size="11"><CircleCheck /></el-icon>
      <b>{{ info.info || t('status.ready') }}</b>
    </span>
    <span v-if="info.left" class="sb-item ellipsis" :title="info.left">
      {{ info.left }}
    </span>
    <span v-if="info.extra" class="sb-item">{{ info.extra }}</span>

    <div class="sb-right">
      <span class="sb-item">{{ settings.resolvedTheme === 'dark' ? 'Dark' : 'Light' }}</span>
      <span class="sb-item">{{ settings.locale === 'zh-CN' ? '简体中文' : 'English' }}</span>
      <span class="sb-item">v0.1.0</span>
    </div>
  </footer>
</template>

<style scoped>
.ellipsis {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  max-width: 44vw;
  font-family: var(--font-mono);
  font-size: 11px;
}
</style>
