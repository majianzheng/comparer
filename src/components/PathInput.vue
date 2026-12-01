<script setup lang="ts">
import { computed, nextTick, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { ElMessage } from 'element-plus'
import { pickFile, pickFolder, remoteFetch, remoteFetchTree, isRemotePath, type RemoteRequest } from '@/api'
import RemoteDialog from './RemoteDialog.vue'

/**
 * 路径输入框：本地文件/文件夹、远程文件/文件夹都可以在这里选择。
 * 远程端取回后落成本地临时路径，后续比较逻辑完全复用本地会话。
 */
const props = withDefaults(
  defineProps<{
    modelValue: string
    placeholder?: string
    icon?: string
    mode?: 'file' | 'folder'
    allowRemote?: boolean
  }>(),
  { placeholder: '', icon: 'Document', mode: 'file', allowRemote: true }
)

const emit = defineEmits<{
  (e: 'update:modelValue', v: string): void
  (e: 'submit', v: string): void
}>()

const { t } = useI18n()
const text = ref(props.modelValue)
const focused = ref(false)
const input = ref<HTMLInputElement | null>(null)
const showRemote = ref(false)
const remoteActive = ref(false)
const remoteBusy = ref(false)

watch(
  () => props.modelValue,
  (v) => {
    if (!focused.value && v !== text.value) text.value = v
    if (!v) {
      remoteActive.value = false
    } else {
      // 后端维护「本地临时路径 ↔ 远端」映射，这里按路径判断，保证标记准确（包括来自文件夹比较的路径）
      isRemotePath(v).then((r) => {
        if (props.modelValue === v) remoteActive.value = r
      }).catch(() => {})
    }
  },
  { immediate: true }
)

const iconName = computed(() => (props.mode === 'folder' ? props.icon || 'Folder' : props.icon || 'Document'))
const remoteTitle = computed(() => (props.mode === 'folder' ? t('remote.folderTitle') : t('remote.fileTitle')))

function clean(v: string): string {
  return v.trim().replace(/^["']|["']$/g, '').trim()
}

function commit() {
  const v = clean(text.value)
  if (v === text.value) text.value = v
  if (v !== props.modelValue) emit('update:modelValue', v)
}

function onBlur() {
  focused.value = false
  commit()
}

function onEnter() {
  commit()
  emit('submit', clean(text.value))
}

function reset() {
  text.value = props.modelValue
  input.value?.blur()
}

async function browse() {
  const cur = clean(text.value)
  const p =
    props.mode === 'folder'
      ? await pickFolder(t('text.selectFile'), cur || undefined)
      : await pickFile(t('text.selectFile'), cur || undefined)
  if (!p) return
  remoteActive.value = false
  text.value = p
  emit('update:modelValue', p)
  emit('submit', p)
  await nextTick()
}

async function chooseRemote(req: RemoteRequest) {
  remoteBusy.value = true
  try {
    const result =
      props.mode === 'folder'
        ? await remoteFetchTree(req)
        : await remoteFetch(req)
    remoteActive.value = true
    text.value = result.path
    emit('update:modelValue', result.path)
    emit('submit', result.path)
    await nextTick()
  } catch (e: any) {
    ElMessage.error(String(e?.message ?? e))
  } finally {
    remoteBusy.value = false
  }
}
</script>

<template>
  <div class="path-field" :class="{ empty: !modelValue, focused }">
    <span class="ico"><el-icon :size="13"><component :is="iconName" /></el-icon></span>
    <input
      ref="input"
      v-model="text"
      class="pf-input"
      :placeholder="placeholder"
      spellcheck="false"
      autocomplete="off"
      @focus="focused = true"
      @blur="onBlur"
      @keydown.enter.prevent="onEnter"
      @keydown.esc.prevent="reset"
    />
    <span v-if="remoteActive" class="remote-badge" :title="t('remote.activeHint')">REMOTE</span>
    <button
      v-if="allowRemote"
      class="pf-btn"
      type="button"
      :title="remoteTitle"
      :disabled="remoteBusy"
      @mousedown.prevent
      @click="showRemote = true"
    >
      <el-icon :size="12"><Cloudy /></el-icon>
    </button>
    <button class="pf-btn" type="button" :title="t('common.browse')" @mousedown.prevent @click="browse">
      <el-icon :size="12"><FolderOpened /></el-icon>
    </button>
    <RemoteDialog
      v-model="showRemote"
      single
      :folder="props.mode === 'folder'"
      :title="remoteTitle"
      @select="chooseRemote"
    />
  </div>
</template>

<style scoped>
.path-field {
  position: relative;
}
.remote-badge {
  font-size: 9px;
  color: var(--accent);
  border: 1px solid var(--accent);
  border-radius: 3px;
  padding: 0 3px;
  margin-right: 2px;
}
</style>
