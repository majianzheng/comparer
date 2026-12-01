<script setup lang="ts">
import { computed, nextTick, onActivated, onBeforeUnmount, reactive, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { ElMessage, ElMessageBox } from 'element-plus'
import {
  compareDocuments,
  compareText,
  recompare,
  saveTextLines,
  syncTextBlock,
  type DiffRow,
  type RowKind,
  type Span,
  type TextCompareResult
} from '@/api'
import { useSessions, type Session } from '@/stores/sessions'
import { useStatus } from '@/stores/status'
import { useSettings } from '@/stores/settings'
import { useBus } from '@/stores/bus'
import { useVirtual, useCharWidth } from '@/composables/useVirtual'
import { decorate, langForFile } from '@/composables/useHighlight'
import PathInput from '@/components/PathInput.vue'
import SaveIcon from '@/components/SaveIcon.vue'

const props = defineProps<{ session: Session }>()
const { t, locale } = useI18n()
const sessions = useSessions()
const status = useStatus()
const settings = useSettings()
const bus = useBus()

const isDoc = computed(() => props.session.kind === 'doc')

const ROW_H = 20
const GUTTER = 54

const left = ref(props.session.left || '')
const right = ref(props.session.right || '')
const ignoreWhitespace = ref(settings.rulesIgnoreWhitespace)
const ignoreCase = ref(settings.rulesIgnoreCase)
const onlyDiff = ref(false)
const showWs = ref(settings.showWhitespace)
const busy = ref(false)
const error = ref('')
const result = ref<TextCompareResult | null>(null)
const rows = ref<RowX[]>([])
const activeOrig = ref(-1)
const flashOrig = ref(-1)
const cursor = ref(-1)

const leftPane = ref<HTMLElement | null>(null)
const rightPane = ref<HTMLElement | null>(null)
const charW = useCharWidth("'Cascadia Mono', 'JetBrains Mono', 'Consolas', monospace", 12)

type RowX = DiffRow & { orig: number }

/**
 * 后端只传差异行，这里按序号把等值行补出来。
 * 行号靠左右指针推进，不需要后端再传一遍。
 */
function expandRows(total: number, diffs: DiffRow[]): RowX[] {
  const out: RowX[] = new Array(total)
  let d = 0
  let li = 0
  let ri = 0
  for (let i = 0; i < total; i++) {
    const diff = d < diffs.length && diffs[d].idx === i ? diffs[d] : null
    if (diff) {
      if (diff.l != null) li = diff.l
      if (diff.r != null) ri = diff.r
      out[i] = { ...diff, orig: i }
      d++
    } else {
      li++
      ri++
      out[i] = { idx: i, l: li, r: ri, k: 'equal', orig: i }
    }
  }
  return out
}
interface Seg {
  t: string
  h: boolean
  /** highlight.js 类名（语法着色） */
  c?: string
  /** 不可见字符替换出来的可视化字形 */
  ws?: boolean
  /** 行尾标记（显示空白字符时才有） */
  eol?: boolean
  /** 悬停说明：到底是空格、制表符还是 CR / LF */
  title?: string
}
interface VRow {
  i: number
  orig: number
  k: RowKind
  l: number | null
  r: number | null
  lsegs: Seg[]
  rsegs: Seg[]
  wsOnly: boolean
  lcls: string
  rcls: string
}

/* ---------------- 行内区间 → 渲染段 ---------------- */

function buildSegs(text: string, spans: Span[]): Seg[] {
  if (!spans.length) return text ? [{ t: text, h: false }] : []
  const chars = Array.from(text)
  const out: Seg[] = []
  let pos = 0
  for (const sp of spans) {
    if (sp.s > pos) out.push({ t: chars.slice(pos, sp.s).join(''), h: false })
    if (sp.e > sp.s) out.push({ t: chars.slice(sp.s, sp.e).join(''), h: true })
    pos = Math.max(pos, sp.e)
  }
  if (pos < chars.length) out.push({ t: chars.slice(pos).join(''), h: false })
  return out
}

const INVIS: Record<string, string> = {
  '\u00a0': '␣',
  '\u200b': '◦',
  '\u200c': '◦',
  '\u200d': '◦',
  '\u2060': '◦',
  '\ufeff': '◊',
  '\u00ad': '◦',
  '\u3000': '␣␣'
}

function isWide(code: number): boolean {
  return (
    (code >= 0x1100 && code <= 0x115f) ||
    (code >= 0x2e80 && code <= 0xa4cf) ||
    (code >= 0xac00 && code <= 0xd7a3) ||
    (code >= 0xf900 && code <= 0xfaff) ||
    (code >= 0xfe30 && code <= 0xfe6f) ||
    (code >= 0xff00 && code <= 0xff60) ||
    (code >= 0xffe0 && code <= 0xffe6)
  )
}

/**
 * 把不可见字符换成看得见的字形。
 * 差异段里的空格/制表符一律可视化——否则「2 处差异」会变成找不到的幽灵。
 */
function glyphize(segs: Seg[], showAll: boolean, wsRow: boolean): Seg[] {
  const out: Seg[] = []
  // 普通差异里文字本身就能看出不同，不必把每个空格都点出来；
  // 只有「整行仅空白差异」或用户显式打开空白显示时才可视化空格/制表符。
  const vis = showAll || wsRow
  let col = 0
  for (const seg of segs) {
    for (const ch of Array.from(seg.t)) {
      const inDiff = seg.h
      let glyph: string | null = null
      let wsTitle = ''
      const code = ch.codePointAt(0) ?? 0
      if (ch === '\t') {
        const step = 4 - (col % 4)
        // 箭头 + 点：和单个空格的「·」一眼就能分开
        if (vis) {
          glyph = '→' + '·'.repeat(step - 1)
          wsTitle = t('text.wsTab')
        }
        col += step
      } else if (ch === ' ') {
        if (vis) {
          glyph = '·'
          wsTitle = t('text.wsSpace')
        }
        col += 1
      } else if (INVIS[ch]) {
        if (showAll || inDiff) {
          glyph = INVIS[ch]
          wsTitle = `${t('text.wsInvisible')} U+${code.toString(16).toUpperCase().padStart(4, '0')}`
        }
        col += ch === '\u3000' ? 2 : 1
      } else if (code < 0x20) {
        glyph = String.fromCharCode(0x2400 + code)
        wsTitle = `${t('text.wsControl')} U+${code.toString(16).toUpperCase().padStart(4, '0')}`
        col += 1
      } else {
        col += isWide(code) ? 2 : 1
      }

      if (glyph !== null) {
        out.push({ t: glyph, h: inDiff, c: seg.c, ws: true, title: wsTitle })
      } else {
        const last = out[out.length - 1]
        if (last && !last.ws && last.h === inDiff && last.c === seg.c) last.t += ch
        else out.push({ t: ch, h: inDiff, c: seg.c })
      }
    }
  }
  return out
}

/**
 * 行尾标记按真实字符来画：␍ = CR(\r)，␊ = LF(\n)，␍␊ = CRLF。
 * 后端逐行记录了行尾类型，所以混合行尾的文件也能一眼看出是哪一种。
 */
const EOL_GLYPH: Record<string, string> = { CRLF: '␍␊', LF: '␊', CR: '␍' }
const EOL_TITLE: Record<string, string> = {
  CRLF: 'CRLF（\\r\\n 回车 + 换行）',
  LF: 'LF（\\n 换行）',
  CR: 'CR（\\r 回车）'
}
function withEol(segs: Seg[], show: boolean, eol: string): Seg[] {
  const glyph = EOL_GLYPH[eol]
  if (!show || !glyph) return segs
  return [...segs, { t: glyph, h: false, eol: true, title: EOL_TITLE[eol] }]
}

/** 字符索引 → 显示列（CJK 占两列），用于把横向滚动带到差异处。 */
function colOf(text: string, index: number): number {
  let col = 0
  const chars = Array.from(text)
  for (let i = 0; i < index && i < chars.length; i++) {
    const code = chars[i].codePointAt(0) ?? 0
    col += chars[i] === '\t' ? 4 - (col % 4) : isWide(code) ? 2 : 1
  }
  return col
}

/* ---------------- 语法高亮 ---------------- */

const langL = computed(() => (settings.syntax ? langForFile(result.value?.left.name || left.value) : null))
const langR = computed(() => (settings.syntax ? langForFile(result.value?.right.name || right.value) : null))

const segCache = new Map<string, Seg[]>()
function segsFor(text: string, segs: Seg[], lang: string | null): Seg[] {
  if (!lang || !text) return segs
  const key = `${lang}\u0000${text}\u0000${segs.map((s) => (s.h ? '1' : '0')).join('')}`
  const hit = segCache.get(key)
  if (hit) return hit
  const out = decorate(text, segs, lang) as Seg[]
  if (segCache.size > 3000) segCache.clear()
  segCache.set(key, out)
  return out
}

/* ---------------- 视图模型 ---------------- */

const viewRows = computed<RowX[]>(() =>
  onlyDiff.value ? rows.value.filter((r) => r.k !== 'equal') : rows.value
)

const v = useVirtual(ROW_H, computed(() => viewRows.value.length))

const visible = computed<VRow[]>(() => {
  const res = result.value
  if (!res) return []
  const lw = langL.value
  const rw = langR.value
  const all = showWs.value
  const out: VRow[] = []
  for (let i = v.start.value; i < v.end.value; i++) {
    const row = viewRows.value[i]
    if (!row) continue
    const lt = row.l ? res.left.lines[row.l - 1] ?? '' : ''
    const rt = row.r ? res.right.lines[row.r - 1] ?? '' : ''
    out.push({
      i,
      orig: row.orig,
      k: row.k,
      l: row.l,
      r: row.r,
      wsOnly: !!row.wsOnly,
      lsegs: row.l
        ? withEol(
            glyphize(segsFor(lt, buildSegs(lt, row.ls ?? []), lw), all, !!row.wsOnly),
            all,
            res.left.eols?.[row.l - 1] ?? res.left.eol
          )
        : [],
      rsegs: row.r
        ? withEol(
            glyphize(segsFor(rt, buildSegs(rt, row.rs ?? []), rw), all, !!row.wsOnly),
            all,
            res.right.eols?.[row.r - 1] ?? res.right.eol
          )
        : [],
      lcls: row.k === 'equal' || row.k === 'insert' ? '' : 'del',
      rcls: row.k === 'equal' || row.k === 'delete' ? '' : 'add'
    })
  }
  return out
})

const totalH = computed(() => viewRows.value.length * ROW_H)
const eolCols = computed(() => (showWs.value ? 3 : 0))
const contentWL = computed(
  () => GUTTER + 26 + (Math.max(20, result.value?.left.maxCols ?? 0) + eolCols.value) * charW.value
)
const contentWR = computed(
  () => GUTTER + 26 + (Math.max(20, result.value?.right.maxCols ?? 0) + eolCols.value) * charW.value
)

/**
 * 「一处差异」= 一段连续的非等值行（内容块），不是单行。
 * 比如右侧多出 5 行，应该算 1 处，点「下一处」直接跳到下一段，
 * 而不是一行一行地挪。
 */
interface DiffBlock {
  start: number
  end: number
}
const diffBlocks = computed<DiffBlock[]>(() => {
  const out: DiffBlock[] = []
  rows.value.forEach((r, i) => {
    if (r.k === 'equal') return
    const last = out[out.length - 1]
    if (last && i === last.end + 1) last.end = i
    else out.push({ start: i, end: i })
  })
  return out
})
const diffCount = computed(() => diffBlocks.value.length)
/** 完整行列表的下标 → 当前视图下标（「仅显示差异」打开时两者不同） */
const viewIndexByOrig = computed(() => {
  const m = new Map<number, number>()
  viewRows.value.forEach((r, i) => m.set(r.orig, i))
  return m
})
const activeBlock = computed(() => (cursor.value >= 0 ? diffBlocks.value[cursor.value] ?? null : null))
const wsOnlyCount = computed(() => rows.value.filter((r) => r.wsOnly).length)

const stats = computed(() => result.value?.stats ?? null)

/* ---------------- 比较 ---------------- */

let runSeq = 0
/**
 * full=false 且已有结果时走 recompare：只回传差异行，省掉整份文本的 IPC。
 * 选项切换（忽略空白/大小写）就是这条路径。
 */
async function run(full = false) {
  if (!left.value || !right.value) return
  const my = ++runSeq
  const reuse = !full && !!result.value
  busy.value = true
  error.value = ''
  try {
    const opts = { ignoreWhitespace: ignoreWhitespace.value, ignoreCase: ignoreCase.value }
    let res: TextCompareResult
    if (reuse) {
      const rowsOnly = await recompare(left.value, right.value, isDoc.value ? 'doc' : 'text', opts)
      if (my !== runSeq) return
      res = { ...result.value!, total: rowsOnly.total, diffs: rowsOnly.diffs, stats: rowsOnly.stats }
    } else {
      res = isDoc.value
        ? await compareDocuments(left.value, right.value, opts)
        : await compareText(left.value, right.value, opts)
    }
    if (my !== runSeq) return
    segCache.clear()
    result.value = res
    rows.value = expandRows(res.total, res.diffs)
    reapplyPending()
    activeOrig.value = -1
    flashOrig.value = -1
    cursor.value = -1
    sessions.patch(props.session.id, { left: left.value, right: right.value })
    publishStatus()
    await nextTick()
    v.bind(leftPane.value)
    setScroll(0)
  } catch (e: any) {
    if (my !== runSeq) return
    error.value = String(e?.message ?? e)
    result.value = null
    rows.value = []
  } finally {
    if (my === runSeq) busy.value = false
  }
}

/** 重新比较后把内存里还没保存的手工编辑贴回去（行数变了就丢弃那部分） */
function reapplyPending() {
  const res = result.value
  if (!res) return
  const apply = (lines: string[], map: Map<number, string>, set: typeof dirtyL) => {
    if (!map.size) {
      set.value = new Set()
      return
    }
    const keep = new Set<number>()
    for (const [i, v] of map) {
      if (i < lines.length) {
        lines[i] = v
        keep.add(i)
      }
    }
    set.value = keep
  }
  apply(res.left.lines, pendingL, dirtyL)
  apply(res.right.lines, pendingR, dirtyR)
}

function publishStatus() {
  const res = result.value
  if (!res) {
    status.set(props.session.id, { info: t('status.ready'), left: '' })
    return
  }
  const ws = wsOnlyCount.value
  status.set(props.session.id, {
    info: t('text.stats', { n: diffCount.value }) + (ws ? t('text.wsOnlyCount', { n: ws }) : ''),
    left: left.value,
    extra: `+${res.stats.inserted}  ~${res.stats.modified}  −${res.stats.deleted}   |   ${res.left.encoding} · ${res.left.eol}`
  })
}

/* ---------------- 滚动 / 虚拟化 ---------------- */

let suppressUntil = 0

function setScroll(top: number) {
  if (leftPane.value) leftPane.value.scrollTop = top
  if (rightPane.value) rightPane.value.scrollTop = top
  v.scrollTop.value = top
}

function updateCursor(top: number) {
  const blocks = diffBlocks.value
  if (!blocks.length) {
    cursor.value = -1
    return
  }
  const h = leftPane.value?.clientHeight ?? 600
  const first = viewIndexByOrig.value.get(blocks[0].start) ?? -1
  if (first < 0 || first * ROW_H > top + h) {
    cursor.value = -1
    return
  }
  let found = -1
  for (let i = 0; i < blocks.length; i++) {
    const vi = viewIndexByOrig.value.get(blocks[i].start) ?? -1
    if (vi >= 0 && vi * ROW_H <= top + 2) found = i
    else break
  }
  cursor.value = found
}

function onPaneScroll(e: Event) {
  if (edit.on) commitEdit()
  v.onScroll(e)
  const src = e.target as HTMLElement
  const other = src === leftPane.value ? rightPane.value : leftPane.value
  // 两个面板内容等高，任何一侧滚动都把另一侧带到同一位置（不做行号映射）
  if (other && Math.abs(other.scrollTop - src.scrollTop) > 0.5) other.scrollTop = src.scrollTop
  if (menu.open) closeMenu()
  if (performance.now() < suppressUntil) return
  updateCursor(src.scrollTop)
}

/* ---------------- 差异导航 ---------------- */

let flashTimer = 0

function goto(idx: number) {
  const blocks = diffBlocks.value
  if (idx < 0 || idx >= blocks.length) return
  const row = rows.value[blocks[idx].start]
  if (!row) return
  const rowIdx = viewIndexByOrig.value.get(row.orig) ?? -1
  if (rowIdx < 0) return
  activeOrig.value = row.orig
  flashOrig.value = row.orig
  cursor.value = idx
  const h = leftPane.value?.clientHeight ?? 600
  const top = Math.max(0, rowIdx * ROW_H - Math.round(h * 0.3))
  suppressUntil = performance.now() + 300
  setScroll(top)
  revealSpan(row)
  window.clearTimeout(flashTimer)
  flashTimer = window.setTimeout(() => {
    if (flashOrig.value === row.orig) flashOrig.value = -1
  }, 1300)
}

/** 差异字符在横向滚动区域外时，把它带进视野（长行里只差一两个字符时特别有用）。 */
function revealSpan(row: RowX) {
  const res = result.value
  if (!res) return
  // 两侧差异位置常常不同（插入一段、替换长度不等），各算各的横向位置
  const apply = (pane: HTMLElement | null, line: number | null, spans: Span[], lines: string[]) => {
    if (!pane || !line) return
    const text = lines[line - 1] ?? ''
    const col = spans.length ? spans[0].s : 0
    const x = GUTTER + 14 + colOf(text, col) * charW.value
    const w = pane.clientWidth
    if (x < pane.scrollLeft + 24 || x > pane.scrollLeft + w - 48) {
      pane.scrollLeft = Math.max(0, x - Math.round(w * 0.3))
    }
  }
  apply(leftPane.value, row.l, row.ls ?? [], res.left.lines)
  apply(rightPane.value, row.r, row.rs ?? [], res.right.lines)
}

function nextDiff(dir: 1 | -1) {
  const len = diffBlocks.value.length
  if (!len) return
  const cur = cursor.value
  // 按内容块跳转，两端循环
  const idx = cur < 0 ? (dir > 0 ? 0 : len - 1) : (cur + dir + len) % len
  goto(idx)
}

function onRowClick(r: VRow) {
  activeOrig.value = r.k === 'equal' ? -1 : r.orig
  if (r.k === 'equal') return
  const at = diffBlocks.value.findIndex((b) => r.orig >= b.start && r.orig <= b.end)
  if (at >= 0) cursor.value = at
}

/* ---------------- 回写 ---------------- */

function blockAt(orig: number): { start: number; end: number; n: number } | null {
  const rr = rows.value
  if (!rr[orig] || rr[orig].k === 'equal') return null
  let s = orig
  let e = orig
  while (s > 0 && rr[s - 1].k !== 'equal') s--
  while (e + 1 < rr.length && rr[e + 1].k !== 'equal') e++
  return { start: s, end: e, n: e - s + 1 }
}

async function applySync(target: 'left' | 'right', orig: number, single: boolean) {
  if (!result.value) return
  if (isDoc.value) {
    ElMessage.info(t('text.docReadonly'))
    return
  }
  const b = blockAt(orig)
  if (!b) {
    ElMessage.warning(t('text.syncNoBlock'))
    return
  }
  const n = single ? 1 : b.n
  const srcName = target === 'right' ? result.value.left.name : result.value.right.name
  const fileName = target === 'right' ? result.value.right.name : result.value.left.name
  try {
    await ElMessageBox.confirm(t('text.confirmSync', { src: srcName, file: fileName, n }), target === 'right' ? t('text.copyToRight') : t('text.copyToLeft'), {
      type: 'warning',
      confirmButtonText: t('common.ok'),
      cancelButtonText: t('common.cancel')
    })
  } catch {
    return
  }
  try {
    const res = await syncTextBlock(left.value, right.value, target, orig, {
      ignoreWhitespace: ignoreWhitespace.value,
      ignoreCase: ignoreCase.value
    }, single)
    if (res.remote) {
      ElMessage.success(
        single
          ? t('text.rowSyncDoneRemote', { file: fileName, remote: res.remote })
          : t('text.syncDoneRemote', { file: fileName, remote: res.remote })
      )
    } else {
      ElMessage.success(single ? t('text.rowSyncDone', { file: fileName }) : t('text.syncDone', { file: fileName }))
    }
    if (res.backup) ElMessage.info(res.backup)
    activeOrig.value = -1
    await run(true)
  } catch (e: any) {
    ElMessage.error(String(e?.message ?? e))
  }
}

/* ---------------- 手工编辑与保存 ---------------- */

/** 被改过的行（0 基下标），保存后清空 */
const dirtyL = ref<Set<number>>(new Set())
const dirtyR = ref<Set<number>>(new Set())
/** 未保存的编辑内容：重新比较（切选项/换文件）后还要贴回去，不能悄悄丢掉 */
const pendingL = new Map<number, string>()
const pendingR = new Map<number, string>()
const dirtyCount = computed(() => dirtyL.value.size + dirtyR.value.size)
const saving = ref(false)

const edit = reactive({
  on: false,
  side: 'left' as 'left' | 'right',
  /** 1 基行号 */
  line: 0,
  text: '',
  top: 0,
  left: 0,
  width: 0
})
const editEl = ref<HTMLTextAreaElement | null>(null)

/** 保存按钮的提示：有改动时带上行数 */
function saveTitle(side: 'left' | 'right') {
  const n = (side === 'left' ? dirtyL : dirtyR).value.size
  const name = side === 'left' ? t('text.leftSide') : t('text.rightSide')
  return n ? t('text.saveSide', { side: name, n }) : t('text.saveSideNone', { side: name })
}

function linesOf(side: 'left' | 'right'): string[] | null {
  const res = result.value
  if (!res) return null
  return side === 'left' ? res.left.lines : res.right.lines
}

function markDirty(side: 'left' | 'right', idx: number) {
  const cur = side === 'left' ? dirtyL : dirtyR
  const next = new Set(cur.value)
  next.add(idx)
  cur.value = next
}

/**
 * 双击行 → 就地编辑。浮层按固定位置贴在行上，
 * 这样不受画布横向滚动宽度的影响（画布宽度是「最长行」算出来的，往往远大于可视区）。
 */
function startEdit(r: VRow, side: 'left' | 'right') {
  if (isDoc.value || !result.value) return
  const line = side === 'left' ? r.l : r.r
  if (!line) return
  const pane = side === 'left' ? leftPane.value : rightPane.value
  const lines = linesOf(side)
  if (!pane || !lines) return
  commitEdit()
  const box = pane.getBoundingClientRect()
  const top = box.top + r.i * ROW_H - pane.scrollTop
  if (top < box.top - ROW_H || top > box.bottom) return
  edit.on = true
  edit.side = side
  edit.line = line
  edit.text = lines[line - 1] ?? ''
  edit.top = top
  edit.left = box.left + GUTTER + 2
  edit.width = Math.max(240, box.width - GUTTER - 16)
  nextTick(() => {
    editEl.value?.focus()
    editEl.value?.select()
  })
}

function commitEdit() {
  if (!edit.on) return
  edit.on = false
  const side = edit.side
  const lines = linesOf(side)
  const res = result.value
  if (!lines || !res) return
  const idx = edit.line - 1
  if (idx < 0 || idx >= lines.length) return
  // 单行编辑：换行会把后续行号全部错位，直接压成空格
  const val = edit.text.replace(/[\r\n]+/g, ' ')
  const pending = side === 'left' ? pendingL : pendingR
  if (lines[idx] === val) {
    pending.delete(idx)
    return
  }
  lines[idx] = val
  pending.set(idx, val)
  markDirty(side, idx)
  const lt = side === 'left' ? res.left : res.right
  lt.maxCols = Math.max(lt.maxCols, Math.min(20000, colOf(val, Number.MAX_SAFE_INTEGER)))
  segCache.clear()
}

function cancelEdit() {
  edit.on = false
}

async function save(side?: 'left' | 'right') {
  const res = result.value
  if (!res || isDoc.value || saving.value) return
  const sides: ('left' | 'right')[] = []
  if (!side || side === 'left') if (dirtyL.value.size) sides.push('left')
  if (!side || side === 'right') if (dirtyR.value.size) sides.push('right')
  if (!sides.length) return
  saving.value = true
  try {
    for (const s of sides) {
      const lt = s === 'left' ? res.left : res.right
      const out = await saveTextLines(lt.path, lt.lines)
      if (out.remote) {
        ElMessage.success(t('text.savedRemote', { file: lt.name, remote: out.remote }))
      } else {
        ElMessage.success(t('text.savedFile', { file: lt.name, enc: out.encoding }))
      }
    }
    pendingL.clear()
    pendingR.clear()
    dirtyL.value = new Set()
    dirtyR.value = new Set()
    await run(true)
  } catch (e: any) {
    ElMessage.error(String(e?.message ?? e))
  } finally {
    saving.value = false
  }
}

function onKeySave(e: KeyboardEvent) {
  if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 's') {
    e.preventDefault()
    if (edit.on) commitEdit()
    void save()
  }
}
window.addEventListener('keydown', onKeySave)

/* ---------------- 右键菜单 ---------------- */

const menu = reactive({
  open: false,
  x: 0,
  y: 0,
  row: null as VRow | null,
  side: 'left' as 'left' | 'right'
})

function openMenu(e: MouseEvent, r: VRow, side: 'left' | 'right') {
  e.preventDefault()
  if (r.l === null && r.r === null) return
  menu.open = true
  menu.row = r
  menu.side = side
  menu.x = Math.min(e.clientX, window.innerWidth - 250)
  menu.y = Math.min(e.clientY, window.innerHeight - 300)
  activeOrig.value = r.k === 'equal' ? -1 : r.orig
}

function closeMenu() {
  menu.open = false
  menu.row = null
}

const menuHasDiff = computed(() => !!menu.row && menu.row.k !== 'equal' && !isDoc.value)
const menuHasBlock = computed(() => {
  const r = menu.row
  if (!r || r.k === 'equal' || isDoc.value) return false
  return !!blockAt(r.orig)
})

async function menuSync(target: 'left' | 'right', single: boolean) {
  const r = menu.row
  closeMenu()
  if (!r) return
  await applySync(target, r.orig, single)
}

const menuHasLine = computed(() => {
  const r = menu.row
  if (!r) return false
  return menu.side === 'left' ? r.l !== null : r.r !== null
})

function menuEdit() {
  const r = menu.row
  const side = menu.side
  closeMenu()
  if (r) startEdit(r, side)
}

async function menuCopyText() {
  const r = menu.row
  closeMenu()
  if (!r || !result.value) return
  const txt = (menu.side === 'left' || r.r === null ? result.value.left : result.value.right).lines
  const n = menu.side === 'left' || r.r === null ? r.l : r.r
  const line = n ? txt[n - 1] ?? '' : ''
  try {
    await navigator.clipboard.writeText(line)
    ElMessage.success(t('text.copied'))
  } catch {
    ElMessage.error(t('text.copied'))
  }
}

function onDocMouseDown(e: MouseEvent) {
  if (!menu.open) return
  const el = e.target as HTMLElement
  if (el.closest('.row-menu')) return
  closeMenu()
}
function onKeyDown(e: KeyboardEvent) {
  if (e.key === 'Escape' && menu.open) closeMenu()
}
window.addEventListener('mousedown', onDocMouseDown, true)
window.addEventListener('keydown', onKeyDown)
onBeforeUnmount(() => {
  window.removeEventListener('mousedown', onDocMouseDown, true)
  window.removeEventListener('keydown', onKeyDown)
  window.removeEventListener('keydown', onKeySave)
  window.clearTimeout(flashTimer)
})

/* ---------------- 文件与命令 ---------------- */

async function submitPath() {
  if (!left.value || !right.value) {
    ElMessage.warning(t('text.needBoth'))
    return
  }
  await run(true)
}

async function swap() {
  const l = left.value
  left.value = right.value
  right.value = l
  await run(true)
}

function openHex() {
  sessions.add('hex', { left: left.value, right: right.value })
}

function toggleWhitespace() {
  showWs.value = !showWs.value
  settings.setShowWhitespace(showWs.value)
}

watch(
  () => [props.session.left, props.session.right],
  ([l, r]) => {
    if (!l || !r) return
    if (l === left.value && r === right.value) return
    left.value = l as string
    right.value = r as string
    run(true)
  }
)

let optTimer = 0
watch([ignoreWhitespace, ignoreCase], () => {
  window.clearTimeout(optTimer)
  optTimer = window.setTimeout(() => {
    if (left.value && right.value) run(true)
  }, 120)
})

watch(
  () => bus.seq,
  () => {
    switch (bus.cmd) {
      case 'refresh':
        run(true)
        break
      case 'swap':
        swap()
        break
      case 'copy-to-right':
        if (activeOrig.value >= 0) applySync('right', activeOrig.value, false)
        break
      case 'copy-to-left':
        if (activeOrig.value >= 0) applySync('left', activeOrig.value, false)
        break
      case 'toggle-only-diff':
        onlyDiff.value = !onlyDiff.value
        break
      case 'apply-rules':
        // 「比较规则与过滤器」保存后，当前视图也跟着新规则重算
        ignoreWhitespace.value = settings.rulesIgnoreWhitespace
        ignoreCase.value = settings.rulesIgnoreCase
        break
    }
  }
)

onActivated(() => publishStatus())
watch(locale, () => publishStatus())
watch(() => settings.syntax, () => segCache.clear())

if (left.value && right.value) run(true)
</script>

<template>
  <div class="cmp-view">
    <div class="toolbar">
      <PathInput v-model="left" :placeholder="t('text.leftFile')" @submit="submitPath" />

      <button class="icon-btn" :title="t('common.swap')" @click="swap">
        <el-icon :size="14"><Switch /></el-icon>
      </button>

      <PathInput v-model="right" :placeholder="t('text.rightFile')" @submit="submitPath" />

      <div class="tool-sep" />

      <el-checkbox v-model="ignoreWhitespace" size="small">{{ t('text.ignoreWhitespace') }}</el-checkbox>
      <el-checkbox v-model="ignoreCase" size="small">{{ t('text.ignoreCase') }}</el-checkbox>

      <button
        class="btn icon-only"
        :class="{ on: showWs }"
        :title="(showWs ? t('text.hideWhitespace') : t('text.showWhitespace')) + ' · ' + t('text.wsLegend')"
        @click="toggleWhitespace"
      >
        <span class="pilcrow">¶</span>
      </button>

      <div class="tool-sep" />

      <div class="nav-group">
        <button class="btn icon-only" :disabled="!diffCount" :title="t('text.prevDiff')" @click="nextDiff(-1)">
          <el-icon :size="13"><ArrowUp /></el-icon>
        </button>
        <span class="nav-count">{{ diffCount ? `${cursor + 1}/${diffCount}` : '0/0' }}</span>
        <button class="btn icon-only" :disabled="!diffCount" :title="t('text.nextDiff')" @click="nextDiff(1)">
          <el-icon :size="13"><ArrowDown /></el-icon>
        </button>
      </div>

      <el-checkbox v-model="onlyDiff" size="small">{{ t('text.onlyDiff') }}</el-checkbox>

      <div class="tool-sep" />

      <button
        class="btn icon-only"
        :disabled="activeOrig < 0 || isDoc"
        :title="t('text.copyToLeft')"
        @click="applySync('left', activeOrig, false)"
      >
        <el-icon :size="13"><Back /></el-icon>
      </button>
      <button
        class="btn icon-only"
        :disabled="activeOrig < 0 || isDoc"
        :title="t('text.copyToRight')"
        @click="applySync('right', activeOrig, false)"
      >
        <el-icon :size="13"><Right /></el-icon>
      </button>

      <button class="btn icon-only" :title="t('text.compareNow')" @click="run(true)">
        <el-icon :size="13"><Refresh /></el-icon>
      </button>

      <div class="tb-fill" />

      <span v-if="busy" class="busy-tip">
        <el-icon class="is-loading" :size="12"><Loading /></el-icon>
        {{ t('text.recompare') }}
      </span>

      <span v-if="stats" class="stat-badges">
        <span class="sb add">+{{ stats.inserted }}</span>
        <span class="sb mod">~{{ stats.modified }}</span>
        <span class="sb del">−{{ stats.deleted }}</span>
      </span>
    </div>

    <div v-if="!left || !right" class="pick-wrap">
      <div class="pick-title">{{ t('text.selectFile') }}</div>
      <div class="pick-row">
        <PathInput v-model="left" :placeholder="t('text.leftFile')" @submit="submitPath" />
      </div>
      <div class="pick-row">
        <PathInput v-model="right" :placeholder="t('text.rightFile')" @submit="submitPath" />
      </div>
      <div class="pick-hint">{{ t('text.pathHint') }}</div>
    </div>

    <div v-else-if="error" class="error-block">{{ t('text.loadFailed') }}：{{ error }}</div>

    <div v-else-if="!result" class="loading-block">
      <el-icon class="is-loading" :size="22"><Loading /></el-icon>
      <span>{{ t('common.loading') }}</span>
    </div>

    <template v-else-if="result">
      <div v-if="result.left.binary || result.right.binary" class="warn-bar">
        <el-icon :size="13"><WarningFilled /></el-icon>
        {{ t('text.binaryWarn') }}
        <button class="btn ghost" @click="openHex">{{ t('menu.newHex') }}</button>
      </div>

      <div v-if="!diffCount" class="diff-empty">
        <el-icon :size="26"><Select /></el-icon>
        <div class="de-t">{{ t('text.identicalTitle') }}</div>
        <div class="de-s">{{ t('text.identicalHint') }}</div>
      </div>

      <div v-else class="diff-body">
        <!-- BCompare 式：每个面板自带文件名和保存按钮，保存目标一眼就知道是哪边 -->
        <div class="pane-wrap">
          <div class="pane-head">
            <span class="ph-name" :title="result.left.path">{{ result.left.name }}</span>
            <span v-if="dirtyL.size" class="ph-badge">{{ t('text.unsaved', { n: dirtyL.size }) }}</span>
            <button
              class="ph-save"
              :class="{ dirty: dirtyL.size > 0 }"
              :disabled="dirtyL.size === 0 || isDoc || saving"
              :title="saveTitle('left')"
              @click="save('left')"
            >
              <SaveIcon />
            </button>
          </div>
          <div ref="leftPane" class="diff-pane" @scroll="onPaneScroll">
          <div class="pane-canvas" :style="{ height: totalH + 'px', width: contentWL + 'px' }">
            <div
              v-for="r in visible"
              :key="r.i"
              class="drow"
              :class="{ active: r.orig === activeOrig, flash: r.orig === flashOrig, inblock: !!activeBlock && r.orig >= activeBlock.start && r.orig <= activeBlock.end }"
              :style="{ top: r.i * ROW_H + 'px' }"
              @click="onRowClick(r)"
              @dblclick="startEdit(r, 'left')"
              @contextmenu="openMenu($event, r, 'left')"
            >
              <div class="ln" :class="[r.lcls, { 'ws-only': r.wsOnly, dirty: r.l !== null && dirtyL.has(r.l - 1) }]">
                <span v-if="r.wsOnly" class="wsb" :title="t('text.wsOnlyHint')">␣</span>
                {{ r.l ?? '' }}
              </div>
              <div class="tx" :class="[r.lcls, { empty: r.l === null, dirty: r.l !== null && dirtyL.has(r.l - 1) }]">
                <span
                  v-for="(s, si) in r.lsegs"
                  :key="si"
                  :class="[s.c, s.h ? 'h-l' : '', s.ws ? 'wsg' : '', s.eol ? 'eol' : '']"
                  :title="s.title || undefined"
                  >{{ s.t }}</span
                >
              </div>
            </div>
          </div>
        </div>
        </div>

        <div class="pane-wrap">
          <div class="pane-head">
            <span class="ph-name" :title="result.right.path">{{ result.right.name }}</span>
            <span v-if="dirtyR.size" class="ph-badge">{{ t('text.unsaved', { n: dirtyR.size }) }}</span>
            <button
              class="ph-save"
              :class="{ dirty: dirtyR.size > 0 }"
              :disabled="dirtyR.size === 0 || isDoc || saving"
              :title="saveTitle('right')"
              @click="save('right')"
            >
              <SaveIcon />
            </button>
          </div>
          <div ref="rightPane" class="diff-pane" @scroll="onPaneScroll">
          <div class="pane-canvas" :style="{ height: totalH + 'px', width: contentWR + 'px' }">
            <div
              v-for="r in visible"
              :key="r.i"
              class="drow"
              :class="{ active: r.orig === activeOrig, flash: r.orig === flashOrig, inblock: !!activeBlock && r.orig >= activeBlock.start && r.orig <= activeBlock.end }"
              :style="{ top: r.i * ROW_H + 'px' }"
              @click="onRowClick(r)"
              @dblclick="startEdit(r, 'right')"
              @contextmenu="openMenu($event, r, 'right')"
            >
              <div class="ln" :class="[r.rcls, { 'ws-only': r.wsOnly, dirty: r.r !== null && dirtyR.has(r.r - 1) }]">
                <span v-if="r.wsOnly" class="wsb" :title="t('text.wsOnlyHint')">␣</span>
                {{ r.r ?? '' }}
              </div>
              <div class="tx" :class="[r.rcls, { empty: r.r === null, dirty: r.r !== null && dirtyR.has(r.r - 1) }]">
                <span
                  v-for="(s, si) in r.rsegs"
                  :key="si"
                  :class="[s.c, s.h ? 'h-r' : '', s.ws ? 'wsg' : '', s.eol ? 'eol' : '']"
                  :title="s.title || undefined"
                  >{{ s.t }}</span
                >
              </div>
            </div>
          </div>
        </div>
        </div>
      </div>
    </template>

    <Teleport to="body">
      <textarea
        v-if="edit.on"
        ref="editEl"
        v-model="edit.text"
        class="line-editor"
        spellcheck="false"
        :style="{ left: edit.left + 'px', top: edit.top + 'px', width: edit.width + 'px', height: ROW_H - 1 + 'px' }"
        @keydown.enter.exact.prevent="commitEdit"
        @keydown.esc.prevent="cancelEdit"
        @blur="commitEdit"
      />
      <div v-if="menu.open" class="row-menu" :style="{ left: menu.x + 'px', top: menu.y + 'px' }">
        <div class="rm-title">
          {{ t('text.rowMenu') }}
          <span class="rm-side">{{ menu.side === 'left' ? t('text.leftSide') : t('text.rightSide') }}</span>
        </div>
        <!-- 只在左侧显示「到右侧」，右侧显示「到左侧」：方向跟着右键的位置走 -->
        <button v-if="menu.side === 'left'" class="rm-item" :disabled="!menuHasDiff" @click="menuSync('right', true)">
          <el-icon :size="13"><Right /></el-icon><span>{{ t('text.copyRowRight') }}</span>
        </button>
        <button v-else class="rm-item" :disabled="!menuHasDiff" @click="menuSync('left', true)">
          <el-icon :size="13"><Back /></el-icon><span>{{ t('text.copyRowLeft') }}</span>
        </button>
        <div class="rm-sep" />
        <button v-if="menu.side === 'left'" class="rm-item" :disabled="!menuHasBlock" @click="menuSync('right', false)">
          <el-icon :size="13"><DArrowRight /></el-icon><span>{{ t('text.copyBlockRight') }}</span>
        </button>
        <button v-else class="rm-item" :disabled="!menuHasBlock" @click="menuSync('left', false)">
          <el-icon :size="13"><DArrowLeft /></el-icon><span>{{ t('text.copyBlockLeft') }}</span>
        </button>
        <div class="rm-sep" />
        <button class="rm-item" :disabled="isDoc || !menuHasLine" @click="menuEdit()">
          <el-icon :size="13"><EditPen /></el-icon><span>{{ t('text.editLine') }}</span>
        </button>
        <button class="rm-item" @click="menuCopyText">
          <el-icon :size="13"><DocumentCopy /></el-icon><span>{{ t('text.copyLineText') }}</span>
        </button>
        <button class="rm-item" @click="closeMenu(); swap()">
          <el-icon :size="13"><Switch /></el-icon><span>{{ t('menu.swapSides') }}</span>
        </button>
        <button class="rm-item" @click="closeMenu(); run(true)">
          <el-icon :size="13"><Refresh /></el-icon><span>{{ t('text.compareNow') }}</span>
        </button>
      </div>
    </Teleport>
  </div>
</template>

<style scoped>
.tb-fill {
  flex: 1 1 auto;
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
.busy-tip {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  font-size: 11.5px;
  color: var(--text-3);
  margin-right: 8px;
}
.pilcrow {
  font-size: 15px;
  line-height: 1;
}
.btn.icon-only.on {
  border-color: var(--accent);
  color: var(--accent);
  background: var(--accent-soft);
}
.stat-badges {
  display: inline-flex;
  gap: 5px;
  font-family: var(--font-mono);
  font-size: 11px;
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

.warn-bar {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 6px 12px;
  background: rgba(217, 154, 0, 0.1);
  border-bottom: 1px solid var(--border);
  color: #a06a00;
  font-size: 12px;
}
html[data-theme='dark'] .warn-bar {
  color: #f0c069;
}

.diff-empty {
  flex: 1;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 6px;
  color: #2f9e5f;
}
.de-t {
  font-size: 14px;
  font-weight: 600;
  color: var(--text-1);
}
.de-s {
  font-size: 12px;
  color: var(--text-3);
}

.pick-title {
  font-size: 14px;
  font-weight: 600;
  color: var(--text-2);
}
.pick-row .btn {
  flex: 0 0 auto;
}
.pick-hint {
  font-size: 11.5px;
  color: var(--text-3);
  margin-top: 4px;
}
.save-icon {
  position: relative;
}
.save-icon.dirty {
  border-color: var(--accent);
  color: var(--accent);
  background: var(--accent-soft);
}
.save-dot {
  position: absolute;
  top: -5px;
  right: -5px;
  min-width: 14px;
  height: 14px;
  padding: 0 3px;
  border-radius: 7px;
  background: var(--accent);
  color: #fff;
  font-size: 9.5px;
  line-height: 14px;
  text-align: center;
  pointer-events: none;
}
/* 行尾标记：打开「显示空白字符」时每行末尾都挂一个 ¶，否则没空格的行完全看不出变化 */
.eol {
  color: var(--text-3);
  opacity: 0.5;
}
</style>
