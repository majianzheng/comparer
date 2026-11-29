<script setup lang="ts">
import { computed, nextTick, onActivated, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { ElMessage } from 'element-plus'
import {
  compareMerge,
  pickFile,
  pickSavePath,
  shortPath,
  writeTextFile,
  type MergeResult,
  type MergeRow
} from '@/api'
import { useSessions, type Session } from '@/stores/sessions'
import { useStatus } from '@/stores/status'
import { useVirtual } from '@/composables/useVirtual'
import PathInput from '@/components/PathInput.vue'

const props = defineProps<{ session: Session }>()
const { t, locale } = useI18n()
const sessions = useSessions()
const status = useStatus()

const ROW_H = 20
type Choice = 'base' | 'left' | 'right'

const left = ref(props.session.left || '')
const center = ref(props.session.center || '')
const right = ref(props.session.right || '')
const loading = ref(false)
const error = ref('')
const result = ref<MergeResult | null>(null)
const res = ref<Record<number, Choice>>({})
const dirty = ref(false)
const scrollEl = ref<HTMLElement | null>(null)

const rows = computed(() => result.value?.rows ?? [])
const v = useVirtual(ROW_H, computed(() => rows.value.length))
const visible = computed(() => rows.value.slice(v.start.value, v.end.value))
const totalH = computed(() => rows.value.length * ROW_H)

function autoChoice(r: MergeRow): Choice {
  switch (r.k) {
    case 'leftOnly':
    case 'leftChanged':
    case 'bothSame':
      return 'left'
    case 'rightOnly':
    case 'rightChanged':
      return 'right'
    default:
      return 'base'
  }
}

function chosen(rowIndex: number): string | null {
  const r = rows.value[rowIndex]
  if (!r) return null
  const c = res.value[rowIndex] ?? autoChoice(r)
  if (c === 'left') return r.l
  if (c === 'right') return r.r
  return r.c
}

function rowChoice(i: number): Choice {
  const r = rows.value[i]
  return res.value[i] ?? (r ? autoChoice(r) : 'base')
}

async function run() {
  if (!left.value || !center.value || !right.value) return
  loading.value = true
  error.value = ''
  try {
    const result2 = await compareMerge(left.value, center.value, right.value)
    result.value = result2
    const init: Record<number, Choice> = {}
    result2.rows.forEach((r, i) => (init[i] = autoChoice(r)))
    res.value = init
    dirty.value = false
    sessions.patch(props.session.id, { left: left.value, center: center.value, right: right.value, dirty: false })
    publish()
    await nextTick()
    v.bind(scrollEl.value)
  } catch (e: any) {
    error.value = String(e?.message ?? e)
    result.value = null
  } finally {
    loading.value = false
  }
}

function publish() {
  const r = result.value
  if (!r) {
    status.set(props.session.id, { info: t('status.ready') })
    return
  }
  status.set(props.session.id, {
    info: t('merge.conflicts', { n: r.conflicts }),
    left: center.value,
    extra: `${t('merge.leftChanges', { n: r.leftChanges })} · ${t('merge.rightChanges', { n: r.rightChanges })}`
  })
}

async function onPathChanged() {
  if (left.value && center.value && right.value) await run()
}

function setChoice(i: number, c: Choice) {
  res.value = { ...res.value, [i]: c }
  dirty.value = true
  sessions.patch(props.session.id, { dirty: true })
}

function takeAll(c: Choice) {
  const next: Record<number, Choice> = {}
  rows.value.forEach((r, i) => {
    next[i] = r.k === 'conflict' ? c : res.value[i] ?? autoChoice(r)
  })
  res.value = next
  dirty.value = true
  sessions.patch(props.session.id, { dirty: true })
}

const conflictRows = computed(() => rows.value.map((r, i) => ({ r, i })).filter((x) => x.r.k === 'conflict').map((x) => x.i))
let conflictCursor = -1

function gotoConflict(dir: 1 | -1) {
  if (!conflictRows.value.length) return
  conflictCursor = Math.min(conflictRows.value.length - 1, Math.max(0, conflictCursor + dir))
  const idx = conflictRows.value[conflictCursor]
  v.scrollToIndex(idx)
}

function buildText(): string {
  const eol = result.value?.centerEol === 'CRLF' ? '\r\n' : result.value?.centerEol === 'CR' ? '\r' : '\n'
  const out: string[] = []
  rows.value.forEach((_r, i) => {
    const line = chosen(i)
    if (line !== null && line !== undefined) out.push(line)
  })
  return out.join(eol)
}

async function save() {
  if (!result.value) return
  let target = center.value
  if (!target) {
    const p = await pickSavePath(t('merge.save'))
    if (!p) return
    target = p
  }
  try {
    await writeTextFile(target, buildText())
    dirty.value = false
    sessions.patch(props.session.id, { dirty: false, center: target })
    ElMessage.success(t('merge.saved'))
  } catch (e: any) {
    ElMessage.error(String(e?.message ?? e))
  }
}

function lineClass(r: MergeRow) {
  return `k-${r.k}`
}

onActivated(() => publish())
watch(locale, () => publish())

if (left.value && center.value && right.value) run()
</script>

<template>
  <div class="cmp-view">
    <div class="toolbar">
      <PathInput v-model="left" :placeholder="t('merge.left')" @submit="onPathChanged" />
      <PathInput v-model="center" icon="Files" :placeholder="t('merge.center')" @submit="onPathChanged" />
      <PathInput v-model="right" :placeholder="t('merge.right')" @submit="onPathChanged" />

      <div class="tool-sep" />

      <button class="btn icon-only" :title="t('merge.prevConflict')" @click="gotoConflict(-1)">
        <el-icon :size="13"><ArrowUp /></el-icon>
      </button>
      <button class="btn icon-only" :title="t('merge.nextConflict')" @click="gotoConflict(1)">
        <el-icon :size="13"><ArrowDown /></el-icon>
      </button>

      <button class="btn" @click="takeAll('left')">{{ t('merge.takeLeft') }}</button>
      <button class="btn" @click="takeAll('right')">{{ t('merge.takeRight') }}</button>

      <div class="tb-fill" />

      <span v-if="result" class="tiny-stat" :class="{ warn: result.conflicts > 0 }">
        {{ t('merge.conflicts', { n: result.conflicts }) }}
      </span>
      <button class="btn primary" :disabled="!result" @click="save">{{ t('merge.save') }}</button>
    </div>

    <div v-if="!left || !center || !right" class="pick-wrap">
      <div class="pick-title">{{ t('merge.pickThree') }}</div>
      <div class="pick-row">
        <PathInput v-model="left" :placeholder="t('merge.left')" @submit="onPathChanged" />
        <button class="btn primary" :disabled="!left || !center || !right" @click="run">{{ t('home.start') }}</button>
      </div>
      <div class="pick-row">
        <PathInput v-model="center" icon="Files" :placeholder="t('merge.center')" @submit="onPathChanged" />
      </div>
      <div class="pick-row">
        <PathInput v-model="right" :placeholder="t('merge.right')" @submit="onPathChanged" />
      </div>
    </div>

    <div v-else-if="loading" class="loading-block">
      <el-icon class="is-loading" :size="22"><Loading /></el-icon>
    </div>

    <div v-else-if="error" class="error-block">{{ error }}</div>

    <template v-else-if="result">
      <div class="merge-legend">
        <span class="lg k-leftChanged">left</span>
        <span class="lg k-rightChanged">right</span>
        <span class="lg k-conflict">conflict</span>
        <span class="lg-hint">{{ t('merge.hint') }}</span>
      </div>
      <div ref="scrollEl" class="merge-scroll" @scroll="v.onScroll">
        <div class="merge-canvas" :style="{ height: totalH + 'px' }">
          <div
            v-for="(r, idx) in visible"
            :key="v.start.value + idx"
            class="mrow"
            :class="lineClass(r)"
            :style="{ top: (v.start.value + idx) * ROW_H + 'px' }"
          >
            <div class="mcell left">
              <span class="mnum">{{ r.ln ?? '' }}</span>
              <span class="mline">{{ r.l ?? '' }}</span>
            </div>

            <div class="mcell center">
              <span class="mnum">{{ r.cn ?? '' }}</span>
              <span class="mline" :class="{ ghost: chosen(v.start.value + idx) === null }">{{
                chosen(v.start.value + idx) ?? '∅'
              }}</span>
              <span v-if="r.k !== 'equal'" class="mbtns">
                <button :class="{ on: rowChoice(v.start.value + idx) === 'left' }" @click.stop="setChoice(v.start.value + idx, 'left')">L</button>
                <button :class="{ on: rowChoice(v.start.value + idx) === 'base' }" @click.stop="setChoice(v.start.value + idx, 'base')">B</button>
                <button :class="{ on: rowChoice(v.start.value + idx) === 'right' }" @click.stop="setChoice(v.start.value + idx, 'right')">R</button>
              </span>
            </div>

            <div class="mcell right">
              <span class="mnum">{{ r.rn ?? '' }}</span>
              <span class="mline">{{ r.r ?? '' }}</span>
            </div>
          </div>
        </div>
      </div>
    </template>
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
.tiny-stat.warn {
  color: var(--st-conflict);
}
.merge-legend {
  flex: 0 0 auto;
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 4px 12px;
  border-bottom: 1px solid var(--border);
  background: var(--bg-toolbar);
  font-size: 11px;
  color: var(--text-3);
}
.lg {
  padding: 0 6px;
  border-radius: 4px;
  line-height: 16px;
}
.lg.k-leftChanged {
  background: var(--diff-mod-bg);
}
.lg.k-rightChanged {
  background: var(--diff-mod-bg);
}
.lg.k-conflict {
  background: rgba(155, 93, 229, 0.16);
  color: var(--st-conflict);
}
.lg-hint {
  margin-left: auto;
}
.merge-scroll {
  flex: 1 1 auto;
  min-height: 0;
  overflow: auto;
  background: var(--bg-surface);
}
.merge-canvas {
  position: relative;
  min-width: 100%;
}
.mrow {
  position: absolute;
  left: 0;
  right: 0;
  height: 20px;
  line-height: 20px;
  display: flex;
  font-family: var(--font-mono);
  font-size: 12px;
  white-space: pre;
}
.mcell {
  flex: 1 1 0;
  min-width: 0;
  display: flex;
  align-items: stretch;
  overflow: hidden;
  border-right: 1px solid var(--border);
}
.mcell:last-child {
  border-right: 0;
}
.mnum {
  width: 42px;
  flex: 0 0 auto;
  text-align: right;
  padding-right: 7px;
  color: var(--text-3);
  font-size: 10.5px;
  background: var(--bg-subtle);
  border-right: 1px solid var(--border);
  user-select: none;
}
.mline {
  flex: 1 1 auto;
  padding: 0 8px;
  overflow: hidden;
  user-select: text;
}
.mline.ghost {
  color: var(--text-3);
}
.mbtns {
  display: none;
  align-items: center;
  gap: 2px;
  padding-right: 4px;
  flex: 0 0 auto;
}
.mrow:hover .mbtns {
  display: inline-flex;
}
.mbtns button {
  width: 17px;
  height: 15px;
  font-size: 9.5px;
  font-family: var(--font-ui);
  border: 1px solid var(--border);
  background: var(--bg-surface);
  color: var(--text-2);
  border-radius: 3px;
  line-height: 1;
}
.mbtns button.on {
  background: var(--accent);
  border-color: var(--accent);
  color: #fff;
}
.mrow.k-leftChanged .mcell.left .mline {
  background: var(--diff-mod-bg);
}
.mrow.k-rightChanged .mcell.right .mline {
  background: var(--diff-mod-bg);
}
.mrow.k-conflict .mcell.left .mline {
  background: var(--diff-del-bg);
}
.mrow.k-conflict .mcell.right .mline {
  background: var(--diff-add-bg);
}
.mrow.k-conflict .mcell.center .mline {
  background: rgba(155, 93, 229, 0.14);
}
.mrow.k-leftOnly .mcell.left .mline {
  background: var(--diff-add-bg);
}
.mrow.k-rightOnly .mcell.right .mline {
  background: var(--diff-add-bg);
}
</style>
