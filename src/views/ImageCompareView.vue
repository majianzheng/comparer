<script setup lang="ts">
import { computed, onActivated, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { ElMessage } from 'element-plus'
import { imageDiff, toAssetUrl } from '@/api'
import { useSessions, type Session } from '@/stores/sessions'
import { useStatus } from '@/stores/status'
import PathInput from '@/components/PathInput.vue'

const props = defineProps<{ session: Session }>()
const { t, locale } = useI18n()
const sessions = useSessions()
const status = useStatus()

type Mode = 'sideBySide' | 'swipe' | 'difference' | 'blend'

const left = ref(props.session.left || '')
const right = ref(props.session.right || '')
const mode = ref<Mode>('sideBySide')
const opacity = ref(0.5)
const swipePos = ref(50)
const zoom = ref(1)
const panX = ref(0)
const panY = ref(0)
const diffPath = ref('')
const diffPixels = ref<number | null>(null)
const sizeMismatch = ref(false)
const computing = ref(false)
const sizeL = ref<{ w: number; h: number } | null>(null)
const sizeR = ref<{ w: number; h: number } | null>(null)

const urlL = computed(() => (left.value ? toAssetUrl(left.value) : ''))
const urlR = computed(() => (right.value ? toAssetUrl(right.value) : ''))
const diffUrl = computed(() => (diffPath.value ? toAssetUrl(diffPath.value) : ''))

const zoomStyle = computed(() => ({
  transform: `translate(${panX.value}px, ${panY.value}px) scale(${zoom.value})`
}))

function publish() {
  status.set(props.session.id, {
    info: diffPixels.value !== null ? t('image.diffPixels', { n: diffPixels.value }) : t(`image.${mode.value}`),
    left: left.value,
    extra: sizeL.value && sizeR.value ? `${sizeL.value.w}×${sizeL.value.h} · ${sizeR.value.w}×${sizeR.value.h}` : ''
  })
}

function onPathChanged() {
  diffPath.value = ''
  diffPixels.value = null
  sizeMismatch.value = false
  sizeL.value = null
  sizeR.value = null
  sessions.patch(props.session.id, { left: left.value, right: right.value })
  publish()
  if (mode.value === 'difference' && left.value && right.value) computeDiff()
}

function onLoad(side: 'left' | 'right', e: Event) {
  const img = e.target as HTMLImageElement
  const box = { w: img.naturalWidth, h: img.naturalHeight }
  if (side === 'left') sizeL.value = box
  else sizeR.value = box
  publish()
}

/**
 * 差值图交给 Rust 算：asset 协议加载的图片在 WebView 里会污染画布，
 * 前端 canvas.getImageData 必然抛 SecurityError（就是之前的「image diff failed」）。
 */
async function computeDiff() {
  if (!left.value || !right.value) return
  computing.value = true
  try {
    const r = await imageDiff(left.value, right.value)
    diffPath.value = r.path
    diffPixels.value = r.changed
    sizeMismatch.value = !r.sameSize
    sizeL.value = { w: r.leftWidth, h: r.leftHeight }
    sizeR.value = { w: r.rightWidth, h: r.rightHeight }
    publish()
  } catch (e: any) {
    diffPixels.value = null
    ElMessage.error(t('image.diffFailed', { msg: String(e?.message ?? e) }))
  } finally {
    computing.value = false
  }
}

watch(mode, (m) => {
  if (m === 'difference') computeDiff()
  publish()
})

function onWheel(e: WheelEvent) {
  const next = Math.min(8, Math.max(0.15, zoom.value * (e.deltaY < 0 ? 1.12 : 0.9)))
  zoom.value = next
}

let panning = false
let startX = 0
let startY = 0
function startPan(e: MouseEvent) {
  if (e.button !== 0) return
  panning = true
  startX = e.clientX - panX.value
  startY = e.clientY - panY.value
  const move = (ev: MouseEvent) => {
    if (!panning) return
    panX.value = ev.clientX - startX
    panY.value = ev.clientY - startY
  }
  const up = () => {
    panning = false
    window.removeEventListener('mousemove', move)
    window.removeEventListener('mouseup', up)
  }
  window.addEventListener('mousemove', move)
  window.addEventListener('mouseup', up)
}

function resetView() {
  zoom.value = 1
  panX.value = 0
  panY.value = 0
}

function startSwipe(e: MouseEvent) {
  const stage = (e.currentTarget as HTMLElement).parentElement
  if (!stage) return
  const move = (ev: MouseEvent) => {
    const rect = stage.getBoundingClientRect()
    swipePos.value = Math.min(100, Math.max(0, ((ev.clientX - rect.left) / rect.width) * 100))
  }
  const up = () => {
    window.removeEventListener('mousemove', move)
    window.removeEventListener('mouseup', up)
  }
  window.addEventListener('mousemove', move)
  window.addEventListener('mouseup', up)
}

onActivated(() => publish())
watch(locale, () => publish())

if (left.value && right.value) publish()
</script>

<template>
  <div class="cmp-view">
    <div class="toolbar">
      <PathInput v-model="left" icon="Picture" :placeholder="t('home.left')" @submit="onPathChanged" />
      <PathInput v-model="right" icon="Picture" :placeholder="t('home.right')" @submit="onPathChanged" />

      <div class="tool-sep" />

      <div class="seg">
        <button :class="{ on: mode === 'sideBySide' }" @click="mode = 'sideBySide'">{{ t('image.sideBySide') }}</button>
        <button :class="{ on: mode === 'swipe' }" @click="mode = 'swipe'">{{ t('image.swipe') }}</button>
        <button :class="{ on: mode === 'difference' }" @click="mode = 'difference'">{{ t('image.difference') }}</button>
        <button :class="{ on: mode === 'blend' }" @click="mode = 'blend'">{{ t('image.blend') }}</button>
      </div>

      <div v-if="mode === 'blend'" class="opacity-box">
        <span class="field-label">{{ t('image.opacity') }}</span>
        <el-slider v-model="opacity" :min="0" :max="1" :step="0.05" style="width: 110px" />
      </div>

      <div class="tool-sep" />

      <button class="btn icon-only" :title="t('image.zoomOut')" @click="zoom = Math.max(0.15, zoom * 0.9)">
        <el-icon :size="13"><ZoomOut /></el-icon>
      </button>
      <span class="zoom-num">{{ Math.round(zoom * 100) }}%</span>
      <button class="btn icon-only" :title="t('image.zoomIn')" @click="zoom = Math.min(8, zoom * 1.1)">
        <el-icon :size="13"><ZoomIn /></el-icon>
      </button>
      <button class="btn" @click="resetView">{{ t('image.reset') }}</button>

      <div class="tb-fill" />
      <span v-if="sizeMismatch" class="size-warn" :title="t('image.sizeMismatch')">
        <el-icon :size="12"><WarningFilled /></el-icon>
        {{ sizeL && sizeR ? `${sizeL.w}×${sizeL.h} ↔ ${sizeR.w}×${sizeR.h}` : t('image.sizeMismatch') }}
      </span>
      <span v-if="diffPixels !== null" class="tiny-stat">{{ t('image.diffPixels', { n: diffPixels }) }}</span>
    </div>

    <div v-if="!left || !right" class="pick-wrap">
      <div class="pick-title">{{ t('text.selectFile') }}</div>
      <div class="pick-row">
        <PathInput v-model="left" icon="Picture" :placeholder="t('home.left')" @submit="onPathChanged" />
      </div>
      <div class="pick-row">
        <PathInput v-model="right" icon="Picture" :placeholder="t('home.right')" @submit="onPathChanged" />
      </div>
      <div class="pick-hint">{{ t('text.pathHint') }}</div>
    </div>

    <div v-else class="img-stage" @wheel.prevent="onWheel" @mousedown="startPan">
      <template v-if="mode === 'sideBySide'">
        <div class="img-pane">
          <img :src="urlL" :style="zoomStyle" draggable="false" @load="onLoad('left', $event)" />
          <span class="img-label">{{ sizeL ? `${sizeL.w}×${sizeL.h}` : '' }}</span>
        </div>
        <div class="img-pane">
          <img :src="urlR" :style="zoomStyle" draggable="false" @load="onLoad('right', $event)" />
          <span class="img-label">{{ sizeR ? `${sizeR.w}×${sizeR.h}` : '' }}</span>
        </div>
      </template>

      <div v-else-if="mode === 'swipe'" class="swipe-stage">
        <img :src="urlL" class="swipe-img" :style="zoomStyle" draggable="false" />
        <img
          :src="urlR"
          class="swipe-img"
          :style="[zoomStyle, { clipPath: `inset(0 0 0 ${swipePos}%)` }]"
          draggable="false"
        />
        <div class="swipe-bar" :style="{ left: swipePos + '%' }" @mousedown.stop="startSwipe">
          <span class="swipe-knob" />
        </div>
      </div>

      <div v-else-if="mode === 'difference'" class="diff-stage">
        <img v-if="diffUrl" :src="diffUrl" :style="zoomStyle" draggable="false" />
        <div v-if="computing" class="computing">
          <el-icon class="is-loading" :size="20"><Loading /></el-icon>
        </div>
      </div>

      <div v-else class="overlay-stage">
        <img :src="urlL" :style="zoomStyle" draggable="false" />
        <img :src="urlR" :style="[zoomStyle, { opacity }]" class="overlay-top" draggable="false" />
      </div>
    </div>
  </div>
</template>

<style scoped>
.tb-fill {
  flex: 1 1 auto;
}
.zoom-num {
  font-size: 11px;
  color: var(--text-3);
  font-family: var(--font-mono);
  width: 40px;
  text-align: center;
}
.tiny-stat {
  font-size: 11.5px;
  color: var(--st-differ);
  font-family: var(--font-mono);
}
.size-warn {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  font-size: 11.5px;
  color: #a06a00;
  background: rgba(217, 154, 0, 0.12);
  border-radius: 5px;
  padding: 2px 7px;
  margin-right: 8px;
  white-space: nowrap;
}
html[data-theme='dark'] .size-warn {
  color: #f0c069;
}
.pick-hint {
  font-size: 11.5px;
  color: var(--text-3);
  margin-top: 4px;
}
.opacity-box {
  display: inline-flex;
  align-items: center;
  gap: 8px;
}

.swipe-stage,
.diff-stage,
.overlay-stage {
  position: relative;
  flex: 1 1 auto;
  display: flex;
  align-items: center;
  justify-content: center;
  overflow: hidden;
}
.swipe-img,
.diff-stage img,
.overlay-stage img {
  position: absolute;
  inset: 0;
  width: 100%;
  height: 100%;
  object-fit: contain;
}
.overlay-top {
  mix-blend-mode: normal;
}
.swipe-bar {
  position: absolute;
  top: 0;
  bottom: 0;
  width: 2px;
  background: var(--accent);
  cursor: ew-resize;
  z-index: 3;
}
.swipe-knob {
  position: absolute;
  top: 50%;
  left: 50%;
  width: 20px;
  height: 20px;
  margin: -10px 0 0 -10px;
  border-radius: 50%;
  background: var(--accent);
  box-shadow: 0 0 0 3px rgba(255, 255, 255, 0.75);
}
.computing {
  position: absolute;
  inset: 0;
  display: grid;
  place-items: center;
  background: rgba(0, 0, 0, 0.25);
  color: #fff;
}
</style>
