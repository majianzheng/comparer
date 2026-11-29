<script setup lang="ts">
import { computed, nextTick, onActivated, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { formatBytes, hexRead, hexSeek, hexStats } from '@/api'
import { useSessions, type Session } from '@/stores/sessions'
import { useStatus } from '@/stores/status'
import { useVirtual } from '@/composables/useVirtual'
import PathInput from '@/components/PathInput.vue'

const props = defineProps<{ session: Session }>()
const { t, locale } = useI18n()
const sessions = useSessions()
const status = useStatus()

const ROW_H = 18
const bpr = ref(16)

const left = ref(props.session.left || '')
const right = ref(props.session.right || '')
const leftSize = ref(0)
const rightSize = ref(0)
const diffBytes = ref(-1)
const error = ref('')
const leftPane = ref<HTMLElement | null>(null)
const rightPane = ref<HTMLElement | null>(null)
const gotoText = ref('')

let bufStart = 0
let bufL = new Uint8Array(0)
let bufR = new Uint8Array(0)
const version = ref(0)
let loadToken = 0

const totalRows = computed(() => {
  const a = leftSize.value
  const b = rightSize.value
  return Math.ceil(Math.max(a, b) / bpr.value) || 0
})

const v = useVirtual(ROW_H, totalRows, 14)

const rows = computed(() => {
  version.value
  const start = v.start.value
  const end = Math.min(v.end.value, totalRows.value)
  const out: { i: number; base: number; left: (number | null)[]; right: (number | null)[] }[] = []
  for (let i = start; i < end; i++) {
    const base = i * bpr.value
    out.push({ i, base, left: slice(bufL, base - bufStart, bpr.value), right: slice(bufR, base - bufStart, bpr.value) })
  }
  return out
})

function slice(buf: Uint8Array, off: number, len: number): (number | null)[] {
  const out: (number | null)[] = []
  for (let k = 0; k < len; k++) {
    const idx = off + k
    out.push(idx >= 0 && idx < buf.length ? buf[idx] : null)
  }
  return out
}

const CHAR_W = 6.9
const sideW = computed(() =>
  Math.round(82 + bpr.value * 3 * CHAR_W + 20 + bpr.value * CHAR_W + 28)
)

function setScroll(top: number) {
  if (leftPane.value) leftPane.value.scrollTop = top
  if (rightPane.value) rightPane.value.scrollTop = top
  v.scrollTop.value = top
}

const hex = (n: number | null) => (n === null ? '  ' : n.toString(16).toUpperCase().padStart(2, '0'))
const ascii = (n: number | null) => (n === null ? ' ' : n >= 32 && n < 127 ? String.fromCharCode(n) : '.')
const addr = (n: number) => n.toString(16).toUpperCase().padStart(8, '0')

async function ensure(startRow: number, endRow: number) {
  const startByte = Math.max(0, startRow * bpr.value)
  const endByte = endRow * bpr.value
  if (bufL.length && startByte >= bufStart && endByte <= bufStart + bufL.length) return
  const pageBytes = 4096 * 4
  const pageStart = Math.floor(startByte / pageBytes) * pageBytes
  const token = ++loadToken
  try {
    const page = await hexRead(left.value, right.value, pageStart, pageBytes)
    if (token !== loadToken) return
    bufStart = pageStart
    bufL = new Uint8Array(page.left)
    bufR = new Uint8Array(page.right)
    leftSize.value = page.leftSize
    rightSize.value = page.rightSize
    version.value++
  } catch (e: any) {
    error.value = String(e?.message ?? e)
  }
}

async function run() {
  if (!left.value || !right.value) return
  error.value = ''
  bufStart = 0
  bufL = new Uint8Array(0)
  bufR = new Uint8Array(0)
  version.value++
  try {
    const s = await hexStats(left.value, right.value)
    leftSize.value = s.leftSize
    rightSize.value = s.rightSize
    diffBytes.value = s.differingBytes
    sessions.patch(props.session.id, { left: left.value, right: right.value })
    publish()
    await nextTick()
    v.bind(leftPane.value)
    setScroll(0)
    await ensure(0, Math.ceil(800 / bpr.value))
  } catch (e: any) {
    error.value = String(e?.message ?? e)
  }
}

function publish() {
  if (!left.value || !right.value) {
    status.set(props.session.id, { info: t('status.ready') })
    return
  }
  status.set(props.session.id, {
    info: diffBytes.value ? t('hex.differingBytes', { n: diffBytes.value }) : t('hex.identical'),
    left: left.value,
    extra: `${formatBytes(leftSize.value)} ↔ ${formatBytes(rightSize.value)}`
  })
}

async function onPathChanged() {
  if (left.value && right.value) await run()
}

function jump(offset: number) {
  const row = Math.floor(offset / bpr.value)
  v.scrollToIndex(row, true)
  ensure(row - 20, row + 40)
}

async function seek(dir: 1 | -1) {
  const el = leftPane.value
  const cur = el ? Math.floor(el.scrollTop / ROW_H) * bpr.value : 0
  const from = dir > 0 ? cur + bpr.value : Math.max(0, cur)
  const found = await hexSeek(left.value, right.value, from, dir)
  if (found === null || found === undefined) return
  jump(found)
}

function onScroll(e: Event) {
  v.onScroll(e)
  const src = e.target as HTMLElement
  const other = src === leftPane.value ? rightPane.value : leftPane.value
  if (other && Math.abs(other.scrollTop - src.scrollTop) > 0.5) other.scrollTop = src.scrollTop
  ensure(v.start.value, v.end.value)
}

function gotoOffset() {
  const txt = gotoText.value.trim().replace(/^0x/i, '')
  if (!txt) return
  const n = parseInt(txt, 16)
  if (Number.isNaN(n)) return
  jump(n)
}

watch(bpr, async () => {
  version.value++
  bufL = new Uint8Array(0)
  bufR = new Uint8Array(0)
  await nextTick()
  v.bind(leftPane.value)
  await ensure(0, 40)
})

onActivated(() => publish())
watch(locale, () => publish())
watch(v.end, () => ensure(v.start.value, v.end.value))

if (left.value && right.value) run()
</script>

<template>
  <div class="cmp-view">
    <div class="toolbar">
      <PathInput v-model="left" icon="Grid" :placeholder="t('home.left')" @submit="onPathChanged" />
      <PathInput v-model="right" icon="Grid" :placeholder="t('home.right')" @submit="onPathChanged" />

      <div class="tool-sep" />

      <button class="btn icon-only" :title="t('hex.prevDiff')" @click="seek(-1)">
        <el-icon :size="13"><ArrowUp /></el-icon>
      </button>
      <button class="btn icon-only" :title="t('hex.nextDiff')" @click="seek(1)">
        <el-icon :size="13"><ArrowDown /></el-icon>
      </button>

      <div class="goto">
        <span class="field-label">{{ t('hex.offset') }}</span>
        <el-input v-model="gotoText" size="small" placeholder="0x0000" style="width: 110px" @keyup.enter="gotoOffset" />
        <button class="btn icon-only" @click="gotoOffset"><el-icon :size="13"><Right /></el-icon></button>
      </div>

      <div class="seg">
        <button v-for="n in [16, 24, 32]" :key="n" :class="{ on: bpr === n }" @click="bpr = n">{{ n }}</button>
      </div>

      <div class="tb-fill" />
      <span v-if="diffBytes >= 0" class="tiny-stat" :class="{ bad: diffBytes > 0 }">
        {{ diffBytes ? t('hex.differingBytes', { n: diffBytes }) : t('hex.identical') }}
      </span>
    </div>

    <div v-if="!left || !right" class="pick-wrap">
      <div class="pick-title">{{ t('text.selectFile') }}</div>
      <div class="pick-row">
        <PathInput v-model="left" icon="Grid" :placeholder="t('home.left')" @submit="onPathChanged" />
      </div>
      <div class="pick-row">
        <PathInput v-model="right" icon="Grid" :placeholder="t('home.right')" @submit="onPathChanged" />
      </div>
      <div class="pick-hint">{{ t('text.pathHint') }}</div>
    </div>

    <div v-else-if="error" class="error-block">{{ error }}</div>

    <div v-else class="diff-body">
      <div ref="leftPane" class="diff-pane" @scroll="onScroll">
        <div class="hex-canvas" :style="{ height: totalRows * ROW_H + 'px', width: sideW + 'px' }">
          <div v-for="r in rows" :key="r.i" class="hexrow" :style="{ top: r.i * ROW_H + 'px', width: sideW + 'px' }">
            <div class="hexaddr">{{ addr(r.base) }}</div>
            <div class="hexbytes" :style="{ width: Math.round(bpr * 3 * CHAR_W + 16) + 'px' }">
              <span
                v-for="(b, k) in r.left"
                :key="k"
                :class="{ 'hexbyte-diff': r.right[k] !== null && b !== r.right[k] }"
              >{{ hex(b) }}</span>
            </div>
            <div class="hexascii" :style="{ width: Math.round(bpr * CHAR_W + 22) + 'px' }">
              {{ r.left.map((c) => ascii(c)).join('') }}
            </div>
          </div>
        </div>
      </div>

      <div ref="rightPane" class="diff-pane" @scroll="onScroll">
        <div class="hex-canvas" :style="{ height: totalRows * ROW_H + 'px', width: sideW + 'px' }">
          <div v-for="r in rows" :key="r.i" class="hexrow" :style="{ top: r.i * ROW_H + 'px', width: sideW + 'px' }">
            <div class="hexaddr">{{ addr(r.base) }}</div>
            <div class="hexbytes" :style="{ width: Math.round(bpr * 3 * CHAR_W + 16) + 'px' }">
              <span
                v-for="(b, k) in r.right"
                :key="k"
                :class="{ 'hexbyte-diff right': r.left[k] !== null && b !== r.left[k] }"
              >{{ hex(b) }}</span>
            </div>
            <div class="hexascii" :style="{ width: Math.round(bpr * CHAR_W + 22) + 'px' }">
              {{ r.right.map((c) => ascii(c)).join('') }}
            </div>
          </div>
        </div>
      </div>
    </div>
  </div>
</template>

<style scoped>
.tb-fill {
  flex: 1 1 auto;
}
.tiny-stat {
  font-size: 11.5px;
  color: var(--st-right);
  font-family: var(--font-mono);
  white-space: nowrap;
}
.tiny-stat.bad {
  color: var(--st-differ);
}
.goto {
  display: inline-flex;
  align-items: center;
  gap: 6px;
}
.diff-pane {
  font-family: var(--font-mono);
  font-size: 11.5px;
}
.hex-canvas {
  position: relative;
}
.hexrow {
  display: flex;
  height: 18px;
  line-height: 18px;
  white-space: pre;
  position: absolute;
  left: 0;
}
.hexaddr {
  width: 82px;
  flex: 0 0 auto;
  color: var(--text-3);
  background: var(--bg-subtle);
  border-right: 1px solid var(--border);
  padding-left: 8px;
  user-select: none;
  font-size: 10.5px;
}
.hexbytes {
  flex: 0 0 auto;
  padding: 0 8px;
  color: var(--text-1);
  user-select: text;
  overflow: hidden;
}
.hexbytes span {
  padding: 1px 0;
}
.hexascii {
  flex: 0 0 auto;
  color: var(--text-2);
  border-left: 1px solid var(--border);
  padding: 0 8px;
  user-select: text;
  overflow: hidden;
}
.hex-split {
  width: 1px;
  background: var(--border-strong);
  flex: 0 0 auto;
  margin: 0 2px;
}
.hexbyte-diff {
  background: var(--diff-del-inline);
  border-radius: 2px;
  color: #7a1f1f;
}
.hexbyte-diff.right {
  background: var(--diff-add-inline);
  color: #17603c;
}
html[data-theme='dark'] .hexbyte-diff {
  color: #ffdede;
}
html[data-theme='dark'] .hexbyte-diff.right {
  color: #dcffe9;
}
</style>
