<script setup lang="ts">
import { computed, nextTick, onActivated, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { ElMessage } from 'element-plus'
import { compareTables, type TableResult } from '@/api'
import { useSessions, type Session } from '@/stores/sessions'
import { useStatus } from '@/stores/status'
import { useVirtual } from '@/composables/useVirtual'
import PathInput from '@/components/PathInput.vue'

const props = defineProps<{ session: Session }>()
const { t, locale } = useI18n()
const sessions = useSessions()
const status = useStatus()

const ROW_H = 22
const HEAD_H = 26
const COL_W = 134

const left = ref(props.session.left || '')
const right = ref(props.session.right || '')
const delimiter = ref<'auto' | ',' | '\t' | ';'>('auto')
const leftSheet = ref('')
const rightSheet = ref('')
const onlyDiff = ref(false)
const loading = ref(false)
const error = ref('')
const result = ref<TableResult | null>(null)
const leftPane = ref<HTMLElement | null>(null)
const rightPane = ref<HTMLElement | null>(null)
const cursor = ref(-1)
const activeRow = ref(-1)

/** 完整行表，`i` 始终是原始行序号（不受「仅显示差异」影响） */
const allRows = computed(() => (result.value?.rows ?? []).map((r, i) => ({ ...r, i })))
const rows = computed(() =>
  onlyDiff.value ? allRows.value.filter((r) => r.k !== 'equal') : allRows.value
)

const v = useVirtual(ROW_H, computed(() => rows.value.length))
const visible = computed(() => rows.value.slice(v.start.value, v.end.value))

function setScroll(top: number) {
  if (leftPane.value) leftPane.value.scrollTop = top
  if (rightPane.value) rightPane.value.scrollTop = top
  v.scrollTop.value = top
}

function onScroll(e: Event) {
  v.onScroll(e)
  const src = e.target as HTMLElement
  const other = src === leftPane.value ? rightPane.value : leftPane.value
  if (other && Math.abs(other.scrollTop - src.scrollTop) > 0.5) other.scrollTop = src.scrollTop
}

const cols = computed(() => result.value?.cols ?? 0)
const sideW = computed(() => 46 + cols.value * COL_W + 16)
const totalH = computed(() => HEAD_H + rows.value.length * ROW_H)

const leftSheets = computed(() => result.value?.leftSheets ?? [])
const rightSheets = computed(() => result.value?.rightSheets ?? [])
const isBook = computed(() => leftSheets.value.length > 0 || rightSheets.value.length > 0)
/** CSV/TSV 才需要分隔符，Excel 用不上（以左侧类型为准） */
const isDelimited = computed(() => leftSheets.value.length === 0)

/* ---------------- 差异导航 ---------------- */

/** 一处差异 = 一段连续的非等值行，不是单行 */
interface DiffBlock {
  start: number
  end: number
}
const diffBlocks = computed<DiffBlock[]>(() => {
  const out: DiffBlock[] = []
  allRows.value.forEach((r, i) => {
    if (r.k === 'equal') return
    const last = out[out.length - 1]
    if (last && i === last.end + 1) last.end = i
    else out.push({ start: i, end: i })
  })
  return out
})
const diffCount = computed(() => diffBlocks.value.length)
const activeBlock = computed(() => (cursor.value >= 0 ? diffBlocks.value[cursor.value] ?? null : null))
/** 原始行序号 → 当前视图下标 */
const viewIndexOf = (i: number) => (onlyDiff.value ? rows.value.findIndex((r) => r.i === i) : i)
const stats = computed(() => result.value ?? null)

/** 把变化的单元格也带进视野，不能只滚到那一行 */
function revealCell(r: { k: string; cells: number[]; l: number | null; r: number | null }) {
  const res = result.value
  if (!res) return
  let col = r.k === 'replace' && r.cells.length ? r.cells[0] : -1
  if (col < 0) {
    const arr = r.l !== null ? res.leftRows[r.l] : res.rightRows[r.r ?? -1]
    col = arr?.findIndex((cell) => !!cell && !!cell.trim()) ?? -1
  }
  if (col < 0) col = 0
  const x = 46 + col * COL_W + 12
  for (const pane of [leftPane.value, rightPane.value]) {
    if (!pane) continue
    const w = pane.clientWidth
    if (x < pane.scrollLeft + 58 || x > pane.scrollLeft + w - 40) {
      pane.scrollLeft = Math.max(0, x - Math.round(w * 0.3))
    }
  }
}

function goto(i: number) {
  const blocks = diffBlocks.value
  if (i < 0 || i >= blocks.length) return
  const row = allRows.value[blocks[i].start]
  if (!row) return
  const rowIdx = viewIndexOf(row.i)
  if (rowIdx < 0) return
  cursor.value = i
  activeRow.value = row.i
  const h = leftPane.value?.clientHeight ?? 600
  const top = Math.max(0, HEAD_H + rowIdx * ROW_H - Math.round(h * 0.35))
  setScroll(top)
  revealCell(row)
}

function nextDiff(dir: 1 | -1) {
  const len = diffCount.value
  if (!len) return
  const cur = cursor.value
  goto(cur < 0 ? (dir > 0 ? 0 : len - 1) : (cur + dir + len) % len)
}

function onRowClick(r: { i: number; k: string }) {
  if (r.k === 'equal') {
    activeRow.value = -1
    return
  }
  activeRow.value = r.i
  const at = diffBlocks.value.findIndex((b) => r.i >= b.start && r.i <= b.end)
  if (at >= 0) cursor.value = at
}

/* ---------------- 列名 ---------------- */

/** 0 -> A, 25 -> Z, 26 -> AA */
function colName(i: number): string {
  let n = i
  let s = ''
  do {
    s = String.fromCharCode(65 + (n % 26)) + s
    n = Math.floor(n / 26) - 1
  } while (n >= 0)
  return s
}

function cellValue(rowsArr: string[][], idx: number | null, col: number) {
  if (idx === null) return ''
  const r = rowsArr[idx]
  if (!r) return ''
  return r[col] ?? ''
}

/* ---------------- 比较 ---------------- */

async function run() {
  if (!left.value || !right.value) return
  loading.value = true
  error.value = ''
  try {
    const res = await compareTables(left.value, right.value, {
      delimiter: delimiter.value,
      leftSheet: leftSheet.value || null,
      rightSheet: rightSheet.value || null
    })
    result.value = res
    // 首次比较后后端给出实际用到的表名，回填到下拉框
    if (!leftSheet.value) leftSheet.value = res.leftSheet
    if (!rightSheet.value) rightSheet.value = res.rightSheet
    cursor.value = -1
    activeRow.value = -1
    sessions.patch(props.session.id, { left: left.value, right: right.value })
    publish()
    await nextTick()
    v.bind(leftPane.value)
    setScroll(0)
  } catch (e: any) {
    error.value = String(e?.message ?? e)
    result.value = null
  } finally {
    loading.value = false
  }
}

/** 选了一侧的工作表：另一侧有同名表就一起切过去（最常见的「比同一张表」场景） */
function pickSheet(side: 'left' | 'right', name: string) {
  if (side === 'left') {
    leftSheet.value = name
    if (rightSheets.value.includes(name)) rightSheet.value = name
  } else {
    rightSheet.value = name
    if (leftSheets.value.includes(name)) leftSheet.value = name
  }
  run()
}

function publish() {
  const res = result.value
  if (!res) {
    status.set(props.session.id, { info: t('status.ready') })
    return
  }
  const sheetInfo = res.leftSheet || res.rightSheet ? ` · ${res.leftSheet || '-'} ↔ ${res.rightSheet || '-'}` : ''
  status.set(props.session.id, {
    info: t('text.stats', { n: diffCount.value }),
    left: left.value,
    extra: `+${res.inserted} ~${res.modified} −${res.deleted} · ${res.cols} ${t('table.cols')}${sheetInfo}`
  })
}

async function swap() {
  const l = left.value
  left.value = right.value
  right.value = l
  const ls = leftSheet.value
  leftSheet.value = rightSheet.value
  rightSheet.value = ls
  await run()
}

async function submitPath() {
  if (!left.value || !right.value) {
    ElMessage.warning(t('table.needBoth'))
    return
  }
  leftSheet.value = ''
  rightSheet.value = ''
  await run()
}

onActivated(() => publish())
watch(locale, () => publish())
watch(onlyDiff, () => {
  cursor.value = -1
  activeRow.value = -1
  setScroll(0)
})

if (left.value && right.value) run()
</script>

<template>
  <div class="cmp-view">
    <div class="toolbar">
      <PathInput v-model="left" icon="Tickets" :placeholder="t('home.left')" @submit="submitPath" />
      <button class="icon-btn" :title="t('common.swap')" @click="swap">
        <el-icon :size="14"><Switch /></el-icon>
      </button>
      <PathInput v-model="right" icon="Tickets" :placeholder="t('home.right')" @submit="submitPath" />

      <div class="tool-sep" />

      <el-checkbox v-model="onlyDiff" size="small">{{ t('table.onlyDiff') }}</el-checkbox>

      <div class="nav-group">
        <button class="btn icon-only" :disabled="!diffCount" :title="t('text.prevDiff')" @click="nextDiff(-1)">
          <el-icon :size="13"><ArrowUp /></el-icon>
        </button>
        <span class="nav-count">{{ diffCount ? `${cursor + 1}/${diffCount}` : '0/0' }}</span>
        <button class="btn icon-only" :disabled="!diffCount" :title="t('text.nextDiff')" @click="nextDiff(1)">
          <el-icon :size="13"><ArrowDown /></el-icon>
        </button>
      </div>

      <div class="tb-fill" />

      <span v-if="stats" class="stat-badges">
        <span class="sb add">+{{ stats.inserted }}</span>
        <span class="sb mod">~{{ stats.modified }}</span>
        <span class="sb del">−{{ stats.deleted }}</span>
      </span>

      <button class="btn icon-only" :title="t('text.compareNow')" @click="run()">
        <el-icon :size="13"><Refresh /></el-icon>
      </button>
    </div>

    <!-- 工作表 / 分隔符单独占一行，别和路径挤在一起 -->
    <div v-if="result && (isBook || isDelimited)" class="sheet-bar">
      <template v-if="isBook">
        <span class="field-label">{{ t('table.sheet') }}</span>
        <el-select
          :model-value="leftSheet"
          size="small"
          class="sheet-select"
          :disabled="!leftSheets.length"
          :placeholder="leftSheets.length ? t('table.sheet') : t('table.notBook')"
          @change="(s: string) => pickSheet('left', s)"
        >
          <el-option v-for="s in leftSheets" :key="'ls' + s" :label="s" :value="s" />
        </el-select>
        <span class="sheet-arrow">↔</span>
        <el-select
          :model-value="rightSheet"
          size="small"
          class="sheet-select"
          :disabled="!rightSheets.length"
          :placeholder="rightSheets.length ? t('table.sheet') : t('table.notBook')"
          @change="(s: string) => pickSheet('right', s)"
        >
          <el-option v-for="s in rightSheets" :key="'rs' + s" :label="s" :value="s" />
        </el-select>
        <span v-if="leftSheet !== rightSheet" class="sheet-warn" :title="t('table.sheetMismatch')">
          <el-icon :size="12"><WarningFilled /></el-icon>
          {{ t('table.sheetMismatch') }}
        </span>
      </template>

      <template v-if="isDelimited">
        <span class="field-label">{{ t('table.delimiter') }}</span>
        <div class="seg">
          <button :class="{ on: delimiter === 'auto' }" @click="delimiter = 'auto'; run()">{{ t('table.auto') }}</button>
          <button :class="{ on: delimiter === ',' }" @click="delimiter = ','; run()">,</button>
          <button :class="{ on: delimiter === '\t' }" @click="delimiter = '\t'; run()">TAB</button>
          <button :class="{ on: delimiter === ';' }" @click="delimiter = ';'; run()">;</button>
        </div>
      </template>

      <div class="tb-fill" />
      <span v-if="result" class="dim-stat">
        {{ rows.length }} {{ t('table.rows') }} · {{ cols }} {{ t('table.cols') }}
      </span>
    </div>

    <div v-if="!left || !right" class="pick-wrap">
      <div class="pick-title">{{ t('text.selectFile') }}</div>
      <div class="pick-row">
        <PathInput v-model="left" icon="Tickets" :placeholder="t('home.left')" @submit="submitPath" />
      </div>
      <div class="pick-row">
        <PathInput v-model="right" icon="Tickets" :placeholder="t('home.right')" @submit="submitPath" />
      </div>
      <div class="pick-hint">{{ t('text.pathHint') }}</div>
    </div>

    <div v-else-if="loading" class="loading-block">
      <el-icon class="is-loading" :size="22"><Loading /></el-icon>
    </div>

    <div v-else-if="error" class="error-block">{{ error }}</div>

    <div v-else-if="result && !cols" class="diff-empty">
      <el-icon :size="26"><Select /></el-icon>
      <div class="de-t">{{ t('table.emptySheet') }}</div>
      <div class="de-s">{{ t('table.emptySheetHint') }}</div>
    </div>

    <div v-else-if="result" class="diff-body">
      <div ref="leftPane" class="diff-pane" @scroll="onScroll">
        <div class="tbl-canvas" :style="{ height: totalH + 'px', width: sideW + 'px', minWidth: '100%' }">
          <div class="tbl-head" style="width: 100%">
            <div class="tbl-rownum">#</div>
            <div v-for="c in cols" :key="'hl' + c" class="tbl-cell th" :style="{ width: COL_W + 'px' }">
              {{ colName(c - 1) }}
            </div>
          </div>
          <div
            v-for="r in visible"
            :key="r.i"
            class="trow"
            :class="[
              `k-${r.k}`,
              { active: r.i === activeRow, inblock: !!activeBlock && r.i >= activeBlock.start && r.i <= activeBlock.end }
            ]"
            :style="{ top: HEAD_H + r.i * ROW_H + 'px', width: sideW + 'px' }"
            @click="onRowClick(r)"
          >
            <div class="tbl-rownum">{{ r.l !== null ? r.l + 1 : '' }}</div>
            <div
              v-for="c in cols"
              :key="'l' + c"
              class="tbl-cell cl"
              :class="{ changed: r.k === 'replace' && r.cells.includes(c - 1) }"
              :style="{ width: COL_W + 'px' }"
            >{{ cellValue(result.leftRows, r.l, c - 1) }}</div>
          </div>
        </div>
      </div>

      <div ref="rightPane" class="diff-pane" @scroll="onScroll">
        <div class="tbl-canvas" :style="{ height: totalH + 'px', width: sideW + 'px', minWidth: '100%' }">
          <div class="tbl-head" style="width: 100%">
            <div class="tbl-rownum">#</div>
            <div v-for="c in cols" :key="'hr' + c" class="tbl-cell th" :style="{ width: COL_W + 'px' }">
              {{ colName(c - 1) }}
            </div>
          </div>
          <div
            v-for="r in visible"
            :key="r.i"
            class="trow"
            :class="[
              `k-${r.k}`,
              { active: r.i === activeRow, inblock: !!activeBlock && r.i >= activeBlock.start && r.i <= activeBlock.end }
            ]"
            :style="{ top: HEAD_H + r.i * ROW_H + 'px', width: sideW + 'px' }"
            @click="onRowClick(r)"
          >
            <div class="tbl-rownum">{{ r.r !== null ? r.r + 1 : '' }}</div>
            <div
              v-for="c in cols"
              :key="'r' + c"
              class="tbl-cell cr"
              :class="{ changed: r.k === 'replace' && r.cells.includes(c - 1) }"
              :style="{ width: COL_W + 'px' }"
            >{{ cellValue(result.rightRows, r.r, c - 1) }}</div>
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
.dim-stat {
  font-size: 11.5px;
  color: var(--text-3);
  font-family: var(--font-mono);
  white-space: nowrap;
}
.nav-group {
  display: inline-flex;
  align-items: center;
  gap: 2px;
}
.nav-count {
  font-size: 11.5px;
  color: var(--text-3);
  font-family: var(--font-mono);
  min-width: 46px;
  text-align: center;
}
.stat-badges {
  display: inline-flex;
  gap: 5px;
  font-family: var(--font-mono);
  font-size: 11px;
  margin-right: 6px;
}
.stat-badges .sb {
  padding: 1px 6px;
  border-radius: 5px;
}
.sb.add {
  background: var(--diff-add-inline);
  color: #1c5e37;
}
.sb.mod {
  background: var(--diff-mod-bg);
  color: #8a6414;
}
.sb.del {
  background: var(--diff-del-inline);
  color: #7a2020;
}
html[data-theme='dark'] .sb.add {
  color: #c9f5da;
}
html[data-theme='dark'] .sb.mod {
  color: #f0d79a;
}
html[data-theme='dark'] .sb.del {
  color: #ffd4d4;
}

/* 第二行：工作表 / 分隔符 */
.sheet-bar {
  flex: 0 0 auto;
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 5px 10px;
  background: var(--bg-subtle);
  border-bottom: 1px solid var(--border);
  overflow: hidden;
}
.sheet-select {
  width: 148px;
}
.sheet-arrow {
  color: var(--text-3);
  font-size: 11px;
}
.sheet-warn {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  font-size: 11.5px;
  color: #a06a00;
  background: rgba(217, 154, 0, 0.12);
  border-radius: 5px;
  padding: 2px 7px;
  white-space: nowrap;
}
html[data-theme='dark'] .sheet-warn {
  color: #f0c069;
}
.pick-hint {
  font-size: 11.5px;
  color: var(--text-3);
  margin-top: 4px;
}

.tbl-canvas {
  position: relative;
}
.tbl-head {
  position: sticky;
  top: 0;
  left: 0;
  z-index: 5;
  display: flex;
  align-items: stretch;
  height: 26px;
  background: var(--bg-subtle);
  border-bottom: 1px solid var(--border);
}
.tbl-cell.th {
  color: var(--text-3);
  font-size: 10.5px;
  font-weight: 600;
  letter-spacing: 0.3px;
  font-family: var(--font-ui);
  text-align: center;
  justify-content: center;
  display: flex;
  align-items: center;
}
.tbl-head .tbl-rownum {
  color: var(--text-3);
  font-size: 10px;
}
.trow {
  position: absolute;
  left: 0;
  height: 22px;
  display: flex;
  align-items: stretch;
  white-space: nowrap;
  cursor: default;
}
.trow:hover {
  background: var(--bg-hover);
}
/* 当前差异块的整段标记 */
.trow.inblock .tbl-rownum {
  box-shadow: inset 2px 0 0 var(--accent);
}
/* 当前定位到的差异行：描边比底色更不容易被单元格配色盖掉 */
.trow.active::after {
  content: '';
  position: absolute;
  inset: 0;
  border-top: 1px solid var(--accent);
  border-bottom: 1px solid var(--accent);
  box-shadow: inset 0 0 0 9999px color-mix(in srgb, var(--accent) 10%, transparent);
  pointer-events: none;
  z-index: 3;
}
.trow.active .tbl-rownum {
  color: var(--accent);
  font-weight: 700;
}
/* side aware row tinting: only the side that actually holds content is tinted */
.trow.k-delete .tbl-cell.cl {
  background: var(--diff-del-bg);
}
.trow.k-insert .tbl-cell.cr {
  background: var(--diff-add-bg);
}
.tbl-cell.changed.cl {
  background: var(--diff-del-inline) !important;
  box-shadow: inset 0 0 0 1px rgba(200, 60, 60, 0.35);
}
.tbl-cell.changed.cr {
  background: var(--diff-add-inline) !important;
  box-shadow: inset 0 0 0 1px rgba(40, 160, 100, 0.35);
}
.tbl-rownum {
  position: sticky;
  left: 0;
  z-index: 2;
}
</style>
