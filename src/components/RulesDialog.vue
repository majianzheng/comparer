<script setup lang="ts">
import { reactive, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { ElMessage } from 'element-plus'
import { useSettings } from '@/stores/settings'
import { useBus } from '@/stores/bus'

/** 工具 → 比较规则与过滤器：集中设置新建比较的默认规则。 */
const visible = defineModel<boolean>({ default: false })
const { t } = useI18n()
const settings = useSettings()
const bus = useBus()

const form = reactive({
  ignoreWhitespace: false,
  ignoreCase: false,
  filters: '',
  compareMode: 'sizeTime' as 'sizeTime' | 'size' | 'content',
  showHidden: false,
  ignoreCaseNames: false
})

function load() {
  form.ignoreWhitespace = settings.rulesIgnoreWhitespace
  form.ignoreCase = settings.rulesIgnoreCase
  form.filters = settings.folderFilters
  form.compareMode = settings.folderCompareMode
  form.showHidden = settings.folderShowHidden
  form.ignoreCaseNames = settings.folderIgnoreCaseNames
}

watch(visible, (v) => {
  if (v) load()
})

function save() {
  settings.setRules({ ...form })
  // 让已经打开的视图也按新规则重新比较
  bus.emit('apply-rules')
  visible.value = false
  ElMessage.success(t('rules.saved'))
}
</script>

<template>
  <el-dialog v-model="visible" :title="t('menu.rules')" width="540px" align-center>
    <div class="rules-body">
      <div class="set-group">{{ t('rules.textRules') }}</div>
      <div class="set-row">
        <span>{{ t('text.ignoreWhitespace') }}</span>
        <el-switch v-model="form.ignoreWhitespace" />
      </div>
      <div class="set-row">
        <span>{{ t('text.ignoreCase') }}</span>
        <el-switch v-model="form.ignoreCase" />
      </div>
      <div class="set-hint">{{ t('rules.textHint') }}</div>

      <div class="set-group">{{ t('rules.folderRules') }}</div>
      <div class="set-row">
        <span>{{ t('folder.compareMode') }}</span>
        <el-radio-group v-model="form.compareMode" size="small">
          <el-radio-button value="sizeTime">{{ t('folder.sizeTime') }}</el-radio-button>
          <el-radio-button value="size">{{ t('folder.sizeOnly') }}</el-radio-button>
          <el-radio-button value="content">{{ t('folder.content') }}</el-radio-button>
        </el-radio-group>
      </div>
      <div class="set-col">
        <span>{{ t('folder.filter') }}</span>
        <el-input
          v-model="form.filters"
          type="textarea"
          :rows="3"
          spellcheck="false"
          :placeholder="t('folder.filterPlaceholder')"
        />
      </div>
      <div class="set-row">
        <span>{{ t('rules.showHidden') }}</span>
        <el-switch v-model="form.showHidden" />
      </div>
      <div class="set-row">
        <span>{{ t('rules.ignoreCaseNames') }}</span>
        <el-switch v-model="form.ignoreCaseNames" />
      </div>
      <div class="set-hint">{{ t('rules.folderHint') }}</div>
    </div>

    <template #footer>
      <el-button size="small" @click="visible = false">{{ t('common.cancel') }}</el-button>
      <el-button size="small" type="primary" @click="save">{{ t('rules.apply') }}</el-button>
    </template>
  </el-dialog>
</template>

<style scoped>
.rules-body {
  display: flex;
  flex-direction: column;
  gap: 10px;
}
.set-group {
  font-size: 11px;
  font-weight: 700;
  letter-spacing: 0.6px;
  color: var(--text-3);
  margin-top: 4px;
}
.set-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  font-size: 12.5px;
  color: var(--text-1);
}
.set-col {
  display: flex;
  flex-direction: column;
  gap: 6px;
  font-size: 12.5px;
  color: var(--text-1);
}
.set-hint {
  font-size: 11px;
  color: var(--text-3);
  line-height: 1.5;
}
</style>
