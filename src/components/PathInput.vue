<script setup lang="ts">
import { computed, nextTick, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { pickFile, pickFolder } from '@/api'

/**
 * 路径输入框：既能手输/粘贴路径，也能点右侧按钮浏览。
 * 早期是一个纯按钮，点一下必然弹对话框，想粘个路径都做不到。
 */
const props = withDefaults(
  defineProps<{
    modelValue: string
    placeholder?: string
    icon?: string
    mode?: 'file' | 'folder'
  }>(),
  { placeholder: '', icon: 'Document', mode: 'file' }
)

const emit = defineEmits<{
  (e: 'update:modelValue', v: string): void
  (e: 'submit', v: string): void
}>()

const { t } = useI18n()
const text = ref(props.modelValue)
const focused = ref(false)
const input = ref<HTMLInputElement | null>(null)

watch(
  () => props.modelValue,
  (v) => {
    if (!focused.value && v !== text.value) text.value = v
  }
)

const iconName = computed(() => (props.mode === 'folder' ? props.icon || 'Folder' : props.icon || 'Document'))

/** 去掉首尾空白和资源管理器「复制为路径」带的引号 */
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
  text.value = p
  emit('update:modelValue', p)
  emit('submit', p)
  await nextTick()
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
    <button class="pf-btn" type="button" :title="t('common.browse')" @mousedown.prevent @click="browse">
      <el-icon :size="12"><FolderOpened /></el-icon>
    </button>
  </div>
</template>
