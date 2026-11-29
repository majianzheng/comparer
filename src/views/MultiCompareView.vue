<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { ElMessage } from 'element-plus'
import {
  detectPair,
  formatBytes,
  formatTime,
  pickFiles,
  quickCompare,
  shortPath,
  type MultiEntry
} from '@/api'
import { useSessions, type Session, type SessionKind } from '@/stores/sessions'
import { useStatus } from '@/stores/status'

const props = defineProps<{ session: Session }>()
const { t } = useI18n()
const sessions = useSessions()
const status = useStatus()

const paths = ref<string[]>(props.session.paths ?? [])
const rows = ref<MultiEntry[]>([])
const loading = ref(false)
const error = ref('')
const selected = ref<string | null>(null)

const base = computed(() => rows.value[0])
const diffCount = computed(() => rows.value.filter((r) => !r.sameAsBase).length)

async function run() {
  if (paths.value.length < 2) {
    rows.value = []
    return
  }
  loading.value = true
  error.value = ''
  try {
    rows.value = await quickCompare(paths.value)
    sessions.patch(props.session.id, { paths: paths.value })
    publish()
  } catch (e: any) {
    error.value = String(e?.message ?? e)
    rows.value = []
  } finally {
    loading.value = false
  }
}

function publish() {
  status.set(props.session.id, {
    info: t('multi.summary', { n: rows.value.length, d: diffCount.value }),
    left: rows.value[0]?.path ?? '',
    extra: ''
  })
}

async function addFiles() {
  const picked = await pickFiles(t('multi.pick'))
  if (!picked.length) return
  const merged = [...new Set([...paths.value, ...picked])]
  paths.value = merged
  await run()
}

async function openPair(row: MultiEntry) {
  const b = base.value
  if (!b) return
  if (b.path === row.path) return
  try {
    const kind = (await detectPair(b.path, row.path)) as SessionKind
    if (kind === 'doc') {
      sessions.add('doc', { left: b.path, right: row.path })
    } else {
      sessions.add(kind, { left: b.path, right: row.path })
    }
  } catch (e: any) {
    ElMessage.error(String(e?.message ?? e))
  }
}

function openMerge() {
  if (rows.value.length < 3) return
  sessions.add('merge', {
    left: rows.value[0].path,
    center: rows.value[1].path,
    right: rows.value[2].path
  })
}

function removePath(p: string) {
  paths.value = paths.value.filter((x) => x !== p)
  run()
}

watch(
  () => props.session.paths,
  (p) => {
    if (p && p.join('|') !== paths.value.join('|')) {
      paths.value = p
      run()
    }
  }
)

if (paths.value.length >= 2) run()
</script>

<template>
  <div class="cmp-view">
    <div class="toolbar">
      <span class="path-chip">
        <span class="ico"><el-icon :size="13"><Files /></el-icon></span>
        <span class="p">{{ base ? base.name : t('multi.noBase') }}</span>
      </span>
      <span class="multi-hint">{{ t('multi.baseHint') }}</span>

      <div class="tool-sep" />
      <button class="btn" :title="t('common.refresh')" @click="run">
        <el-icon :size="13"><Refresh /></el-icon>
      </button>
      <button class="btn" @click="addFiles">
        <el-icon :size="13"><Plus /></el-icon>
        {{ t('multi.addFiles') }}
      </button>
      <button v-if="rows.length === 3" class="btn" @click="openMerge">
        <el-icon :size="13"><Share /></el-icon>
        {{ t('multi.asMerge') }}
      </button>

      <div class="tb-fill" />
      <span class="stat-badges">
        <span class="sb mod" v-if="diffCount">{{ t('multi.differCount', { n: diffCount }) }}</span>
        <span class="sb add" v-else-if="rows.length">{{ t('multi.allSame') }}</span>
      </span>
    </div>

    <div v-if="paths.length < 2" class="pick-wrap">
      <div class="pick-title">{{ t('multi.pick') }}</div>
      <button class="btn primary" @click="addFiles">{{ t('multi.addFiles') }}</button>
    </div>

    <div v-else-if="loading" class="loading-block">
      <el-icon class="is-loading" :size="22"><Loading /></el-icon>
      <span>{{ t('common.loading') }}</span>
    </div>

    <div v-else-if="error" class="error-block">{{ error }}</div>

    <div v-else class="multi-scroll">
      <div class="mgrid-head">
        <div>{{ t('multi.name') }}</div>
        <div>{{ t('multi.folder') }}</div>
        <div class="r">{{ t('multi.size') }}</div>
        <div>{{ t('multi.modified') }}</div>
        <div>{{ t('multi.type') }}</div>
        <div>{{ t('multi.state') }}</div>
        <div />
      </div>

      <div
        v-for="(r, i) in rows"
        :key="r.path"
        class="mrow"
        :class="{ selected: selected === r.path, base: i === 0, differ: !r.sameAsBase }"
        @click="selected = r.path"
        @dblclick="openPair(r)"
      >
        <div class="mname" :title="r.path">
          <el-icon :size="13" class="mico">
            <Folder v-if="r.isDir" />
            <Document v-else />
          </el-icon>
          <span>{{ r.name }}</span>
          <span v-if="i === 0" class="badge">{{ t('multi.base') }}</span>
        </div>
        <div class="mdim" :title="r.path">{{ shortPath(r.path.replace(/[\\/][^\\/]+$/, ''), 34) }}</div>
        <div class="r mono">{{ r.isDir ? '—' : formatBytes(r.size) }}</div>
        <div class="mono dim">{{ formatTime(r.mtime) }}</div>
        <div class="dim">{{ r.detail }}</div>
        <div>
          <span v-if="i === 0" class="st same">—</span>
          <span v-else-if="r.sameAsBase" class="st same">{{ t('multi.same') }}</span>
          <span v-else class="st differ">{{ t('multi.differ') }}</span>
        </div>
        <div class="macts">
          <button v-if="i > 0" class="mini" :title="t('multi.open')" @click.stop="openPair(r)">
            <el-icon :size="12"><Right /></el-icon>
          </button>
          <button class="mini" :title="t('common.remove')" @click.stop="removePath(r.path)">
            <el-icon :size="12"><Close /></el-icon>
          </button>
        </div>
      </div>
    </div>
  </div>
</template>

<style scoped>
.multi-hint {
  font-size: 11.5px;
  color: var(--text-3);
}
.multi-scroll {
  flex: 1 1 auto;
  min-height: 0;
  overflow: auto;
  padding: 0 10px 10px;
}
.mgrid-head,
.mrow {
  display: grid;
  grid-template-columns: minmax(180px, 1.6fr) minmax(120px, 1.4fr) 90px 150px 130px 90px 62px;
  align-items: center;
  gap: 8px;
  font-size: 12px;
}
.mgrid-head {
  position: sticky;
  top: 0;
  z-index: 2;
  height: 30px;
  padding: 0 8px;
  color: var(--text-3);
  font-size: 11.5px;
  background: var(--bg-surface);
  border-bottom: 1px solid var(--border);
}
.mrow {
  height: 32px;
  padding: 0 8px;
  border-bottom: 1px solid var(--border-faint, rgba(0, 0, 0, 0.05));
  border-radius: 6px;
  cursor: default;
}
.mrow:hover {
  background: var(--hover);
}
.mrow.selected {
  background: var(--sel);
}
.mrow.base .mname {
  font-weight: 600;
}
.mrow.differ .mname {
  color: var(--diff-del-fg, #c0392b);
}
.mname {
  display: flex;
  align-items: center;
  gap: 6px;
  min-width: 0;
}
.mname span {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.mico {
  color: var(--text-3);
  flex: 0 0 auto;
}
.badge {
  flex: 0 0 auto;
  font-size: 10px;
  padding: 1px 5px;
  border-radius: 4px;
  background: var(--accent-soft);
  color: var(--accent);
  font-weight: 600;
}
.mdim,
.dim {
  color: var(--text-3);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.mono {
  font-family: var(--font-mono);
  font-size: 11px;
}
.r {
  text-align: right;
}
.st {
  font-size: 11px;
  padding: 1px 6px;
  border-radius: 4px;
}
.st.same {
  color: var(--text-3);
}
.st.differ {
  color: #c0392b;
  background: var(--diff-del-inline, rgba(220, 80, 80, 0.14));
}
.macts {
  display: flex;
  gap: 4px;
  justify-content: flex-end;
}
.mini {
  display: inline-grid;
  place-items: center;
  width: 20px;
  height: 20px;
  border-radius: 4px;
  border: 1px solid transparent;
  background: transparent;
  color: var(--text-3);
  cursor: pointer;
}
.mini:hover {
  background: var(--hover);
  color: var(--text-1);
  border-color: var(--border);
}
</style>
