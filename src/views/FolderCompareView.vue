<script setup lang="ts">
import { computed, nextTick, onActivated, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { ElMessage, ElMessageBox } from 'element-plus'
import {
  compareFolders,
  copyPath,
  deletePath,
  formatBytes,
  formatTime,
  joinPath,
  pickFolder,
  shortPath,
  type FolderCompareResult,
  type FolderEntry,
  type FolderOptions
} from '@/api'
import { useSessions, type Session } from '@/stores/sessions'
import { useStatus } from '@/stores/status'
import { useSettings } from '@/stores/settings'
import { useBus } from '@/stores/bus'
import { useVirtual } from '@/composables/useVirtual'
import PathInput from '@/components/PathInput.vue'

const props = defineProps<{ session: Session }>()
const { t, locale } = useI18n()
const sessions = useSessions()
const status = useStatus()
const settings = useSettings()
const bus = useBus()

const ROW_H = 26

const left = ref(props.session.left || '')
const right = ref(props.session.right || '')
const mode = ref<FolderOptions['compareMode']>(settings.folderCompareMode)
const recursive = ref(true)
const filterText = ref(settings.folderFilters)
const showHidden = ref(settings.folderShowHidden)
const ignoreCaseNames = ref(settings.folderIgnoreCaseNames)
const onlyDiff = ref(false)
const loading = ref(false)
const error = ref('')
const result = ref<FolderCompareResult | null>(null)
const expanded = ref<Set<string>>(new Set())
const selected = ref<string>('')
const scrollEl = ref<HTMLElement | null>(null)

const dirtySet = computed(() => {
  const set = new Set<string>()
  if (!result.value) return set
  for (const e of result.value.entries) {
    if (e.status !== 'same') {
      set.add(e.rel)
      let p = e.rel
      while (p.includes('/')) {
        p = p.slice(0, p.lastIndexOf('/'))
        set.add(p)
      }
    }
  }
  return set
})

const visibleRows = computed<FolderEntry[]>(() => {
  const res = result.value
  if (!res) return []
  const out: FolderEntry[] = []
  for (const e of res.entries) {
    if (onlyDiff.value && !dirtySet.value.has(e.rel)) continue
    const parts = e.rel.split('/')
    let hidden = false
    for (let i = 1; i < parts.length; i++) {
      const anc = parts.slice(0, i).join('/')
      if (!expanded.value.has(anc)) {
        hidden = true
        break
      }
    }
    if (!hidden) out.push(e)
  }
  return out
})

const v = useVirtual(ROW_H, computed(() => visibleRows.value.length))
const visible = computed(() => visibleRows.value.slice(v.start.value, v.end.value))
const totalH = computed(() => visibleRows.value.length * ROW_H)

async function run() {
  if (!left.value || !right.value) return
  loading.value = true
  error.value = ''
  try {
    const res = await compareFolders(left.value, right.value, {
      recursive: recursive.value,
      compareMode: mode.value,
      filters: filterText.value
        .split(/[,;]/)
        .map((s) => s.trim())
        .filter(Boolean),
      showHidden: showHidden.value,
      ignoreCaseNames: ignoreCaseNames.value
    })
    result.value = res
    sessions.patch(props.session.id, { left: left.value, right: right.value })
    // expand first two levels by default
    const set = new Set<string>()
    for (const e of res.entries) {
      if (e.isDir && e.depth < 1) set.add(e.rel)
    }
    expanded.value = set
    selected.value = ''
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
  const res = result.value
  if (!res) {
    status.set(props.session.id, { info: t('status.ready') })
    return
  }
  const s = res.stats
  status.set(props.session.id, {
    info: t('folder.itemCount', { n: s.total }),
    left: left.value,
    extra: `${t('folder.differ')} ${s.differ} · ${t('folder.leftOnly')} ${s.leftOnly} · ${t('folder.rightOnly')} ${s.rightOnly} · ${formatBytes(
      s.leftSize
    )} / ${formatBytes(s.rightSize)} · ${t('folder.elapsed', { n: res.elapsedMs })}`
  })
}

async function onPathChanged() {
  if (left.value && right.value) await run()
}

function swap() {
  const l = left.value
  left.value = right.value
  right.value = l
  if (left.value && right.value) run()
}

function toggle(rel: string) {
  const set = new Set(expanded.value)
  if (set.has(rel)) set.delete(rel)
  else set.add(rel)
  expanded.value = set
}

function expandAll() {
  if (!result.value) return
  expanded.value = new Set(result.value.entries.filter((e) => e.isDir).map((e) => e.rel))
}

function collapseAll() {
  expanded.value = new Set()
}

function select(e: FolderEntry) {
  selected.value = e.rel
}

function activate(e: FolderEntry) {
  if (e.isDir) {
    toggle(e.rel)
    return
  }
  if (e.left && e.right) {
    sessions.add('text', { left: joinPath(left.value, e.rel), right: joinPath(right.value, e.rel) })
  } else if (e.left) {
    sessions.add('text', { left: joinPath(left.value, e.rel) })
  } else if (e.right) {
    sessions.add('text', { left: joinPath(right.value, e.rel) })
  }
}

const current = computed(() => result.value?.entries.find((e) => e.rel === selected.value) || null)

async function copyTo(dir: 'left' | 'right') {
  const e = current.value
  if (!e) return
  const from = dir === 'right' ? e.left : e.right
  if (!from) {
    ElMessage.warning(t('common.none'))
    return
  }
  const src = dir === 'right' ? joinPath(left.value, e.rel) : joinPath(right.value, e.rel)
  const dst = dir === 'right' ? joinPath(right.value, e.rel) : joinPath(left.value, e.rel)
  try {
    const rep = await copyPath(src, dst)
    if (rep.remote) {
      ElMessage.success(t('folder.copiedRemote', { n: rep.files, remote: rep.remote }))
    } else {
      ElMessage.success(t('folder.copied', { n: rep.files }))
    }
    await run()
  } catch (err: any) {
    ElMessage.error(String(err?.message ?? err))
  }
}

async function removeSide(side: 'left' | 'right') {
  const e = current.value
  if (!e) return
  const meta = side === 'left' ? e.left : e.right
  if (!meta) {
    ElMessage.warning(t('common.none'))
    return
  }
  const root = side === 'left' ? left.value : right.value
  const p = joinPath(root, e.rel)
  try {
    await ElMessageBox.confirm(t('folder.confirmDelete', { path: e.rel }), t('common.delete'), {
      type: 'warning',
      confirmButtonText: t('common.delete'),
      cancelButtonText: t('common.cancel')
    })
  } catch {
    return
  }
  try {
    const remote = await deletePath(p)
    ElMessage.success(remote ? t('folder.deletedRemote') : t('folder.deleted'))
    await run()
  } catch (err: any) {
    ElMessage.error(String(err?.message ?? err))
  }
}

function iconFor(e: FolderEntry) {
  if (e.isDir) return expanded.value.has(e.rel) ? 'FolderOpened' : 'Folder'
  return 'Document'
}

function statusLabel(s: string) {
  const key = `folder.${s}` as any
  return t(key)
}

onActivated(() => publish())
watch(locale, () => publish())
watch(
  () => bus.seq,
  () => {
    if (bus.cmd !== 'apply-rules') return
    mode.value = settings.folderCompareMode
    filterText.value = settings.folderFilters
    showHidden.value = settings.folderShowHidden
    ignoreCaseNames.value = settings.folderIgnoreCaseNames
    run()
  }
)

if (left.value && right.value) run()
</script>

<template>
  <div class="cmp-view">
    <div class="toolbar">
      <PathInput v-model="left" icon="Folder" mode="folder" :placeholder="t('home.left')" @submit="onPathChanged" />
      <button class="icon-btn" :title="t('common.swap')" @click="swap">
        <el-icon :size="14"><Switch /></el-icon>
      </button>
      <PathInput v-model="right" icon="Folder" mode="folder" :placeholder="t('home.right')" @submit="onPathChanged" />

      <div class="tool-sep" />

      <div class="seg">
        <button :class="{ on: mode === 'sizeTime' }" @click="mode = 'sizeTime'; run()">{{ t('folder.sizeTime') }}</button>
        <button :class="{ on: mode === 'size' }" @click="mode = 'size'; run()">{{ t('folder.sizeOnly') }}</button>
        <button :class="{ on: mode === 'content' }" @click="mode = 'content'; run()">{{ t('folder.content') }}</button>
      </div>

      <el-checkbox v-model="recursive" size="small" @change="run">{{ t('folder.recursive') }}</el-checkbox>
      <el-checkbox v-model="onlyDiff" size="small">{{ t('folder.onlyDiff') }}</el-checkbox>

      <el-input
        v-model="filterText"
        size="small"
        class="filter-input"
        :placeholder="t('folder.filterPlaceholder')"
        clearable
        @change="run"
      >
        <template #prefix><el-icon :size="12"><Filter /></el-icon></template>
      </el-input>

      <button class="btn icon-only" :title="t('common.refresh')" @click="run">
        <el-icon :size="13"><Refresh /></el-icon>
      </button>
      <button class="btn icon-only" :title="t('folder.expandAll')" @click="expandAll">
        <el-icon :size="13"><Expand /></el-icon>
      </button>
      <button class="btn icon-only" :title="t('folder.collapseAll')" @click="collapseAll">
        <el-icon :size="13"><Fold /></el-icon>
      </button>

      <div class="tool-sep" />

      <button class="btn" :disabled="!current?.left" @click="copyTo('right')">
        {{ t('folder.copyToRight') }}
      </button>
      <button class="btn" :disabled="!current?.right" @click="copyTo('left')">
        {{ t('folder.copyToLeft') }}
      </button>
      <button class="btn" :disabled="!current?.left" @click="removeSide('left')">
        <el-icon :size="12"><Delete /></el-icon>
      </button>
      <button class="btn" :disabled="!current?.right" @click="removeSide('right')">
        <el-icon :size="12"><Delete /></el-icon>
      </button>

      <div class="tb-fill" />
      <span v-if="result" class="tiny-stat">{{ t('folder.itemCount', { n: visibleRows.length }) }}</span>
    </div>

    <div v-if="!left || !right" class="pick-wrap">
      <div class="pick-title">{{ t('folder.compareHint') }}</div>
      <div class="pick-row">
        <PathInput v-model="left" icon="Folder" mode="folder" :placeholder="t('home.left')" @submit="onPathChanged" />
        <button class="btn primary" :disabled="!left || !right" @click="run">{{ t('home.start') }}</button>
      </div>
      <div class="pick-row">
        <PathInput v-model="right" icon="Folder" mode="folder" :placeholder="t('home.right')" @submit="onPathChanged" />
        <span v-if="left && right" class="btn primary" style="visibility: hidden">{{ t('home.start') }}</span>
      </div>
    </div>

    <div v-else-if="loading" class="loading-block">
      <el-icon class="is-loading" :size="22"><Loading /></el-icon>
      <span>{{ t('common.loading') }}</span>
    </div>

    <div v-else-if="error" class="error-block">{{ error }}</div>

    <template v-else-if="result">
      <div class="folder-grid">
        <div class="fgrid-head">
          <div>{{ t('folder.name') }}</div>
          <div class="fsize">{{ t('folder.size') }}</div>
          <div class="ftime">{{ t('folder.modified') }}</div>
          <div class="fsize">{{ t('folder.size') }}</div>
          <div class="ftime">{{ t('folder.modified') }}</div>
          <div>{{ t('folder.status') }}</div>
        </div>
        <div ref="scrollEl" class="fbody" @scroll="v.onScroll">
          <div :style="{ height: totalH + 'px', position: 'relative' }">
            <div
              v-for="(e, idx) in visible"
              :key="e.rel"
              class="frow"
              :class="[`st-${e.status}`, { selected: e.rel === selected }]"
              :style="{ top: (v.start.value + idx) * ROW_H + 'px' }"
              @click="select(e)"
              @dblclick="activate(e)"
            >
              <div class="fname">
                <span class="indent" :style="{ width: e.depth * 13 + 'px' }" />
                <span class="twist" @click.stop="e.isDir && toggle(e.rel)">
                  <el-icon v-if="e.isDir" :size="11">
                    <CaretRight v-if="!expanded.has(e.rel)" />
                    <CaretBottom v-else />
                  </el-icon>
                </span>
                <el-icon :size="13" :style="{ color: e.isDir ? 'var(--accent)' : 'var(--text-3)' }">
                  <component :is="iconFor(e)" />
                </el-icon>
                <span class="nm" :class="{ dir: e.isDir }">{{ e.name }}</span>
              </div>
              <div class="fmeta fsize" :class="{ present: !!e.left }">{{ e.left ? formatBytes(e.left.size) : '—' }}</div>
              <div class="fmeta ftime" :class="{ present: !!e.left }">{{ e.left ? formatTime(e.left.mtime) : '—' }}</div>
              <div class="fmeta fsize" :class="{ present: !!e.right }">{{ e.right ? formatBytes(e.right.size) : '—' }}</div>
              <div class="fmeta ftime" :class="{ present: !!e.right }">{{ e.right ? formatTime(e.right.mtime) : '—' }}</div>
              <div class="fstatus" :class="`st-${e.status}`">
                <span class="dot" :class="e.status" />
                {{ e.isDir && e.status === 'same' ? '' : statusLabel(e.status) }}
              </div>
            </div>
          </div>
        </div>
      </div>
    </template>
  </div>
</template>

<style scoped>
.filter-input {
  width: 190px;
}
.tiny-stat {
  font-size: 11.5px;
  color: var(--text-3);
  white-space: nowrap;
}
.tb-fill {
  flex: 1 1 auto;
}
</style>
