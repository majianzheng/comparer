<script setup lang="ts">
import { computed, defineAsyncComponent, onMounted, onUnmounted, ref, shallowRef, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { ElMessage, ElMessageBox } from 'element-plus'
import { getCurrentWindow } from '@tauri-apps/api/window'
import { getCurrentWebview } from '@tauri-apps/api/webview'
import { getCurrentWebviewWindow } from '@tauri-apps/api/webviewWindow'
import { listen } from '@tauri-apps/api/event'

import TitleBar from './components/TitleBar.vue'
import TabBar from './components/TabBar.vue'
import StatusBar from './components/StatusBar.vue'
import RulesDialog from './components/RulesDialog.vue'
import RemoteDialog from './components/RemoteDialog.vue'
import HomeView from './views/HomeView.vue'

import { useSessions, type Session, type SessionKind } from './stores/sessions'
import { useSettings } from './stores/settings'
import { useHistory } from './stores/history'
import { useBus } from './stores/bus'
import {
  appMeta,
  detectPair,
  detectPaths,
  pickFile,
  pickFiles,
  pickFolder,
  shellMenuSet,
  shellMenuStatus,
  takeCliPaths,
  type FolderOptions
} from './api'

const TextCompareView = defineAsyncComponent(() => import('./views/TextCompareView.vue'))
const FolderCompareView = defineAsyncComponent(() => import('./views/FolderCompareView.vue'))
const HexCompareView = defineAsyncComponent(() => import('./views/HexCompareView.vue'))
const ImageCompareView = defineAsyncComponent(() => import('./views/ImageCompareView.vue'))
const TableCompareView = defineAsyncComponent(() => import('./views/TableCompareView.vue'))
const MergeCompareView = defineAsyncComponent(() => import('./views/MergeCompareView.vue'))
const MultiCompareView = defineAsyncComponent(() => import('./views/MultiCompareView.vue'))

const { t } = useI18n()
const sessions = useSessions()
const settings = useSettings()
const history = useHistory()
const bus = useBus()

const isMaximized = ref(false)
const isWindows = ref(true)
const dragging = ref(false)
const showAbout = ref(false)
const showSettings = ref(false)
const showRules = ref(false)
const showRemote = ref(false)
const remoteFolderMode = ref(false)
const meta = shallowRef<{ version: string; platform: string; arch: string; tauri: string } | null>(null)

const viewMap: Record<SessionKind, any> = {
  home: HomeView,
  text: TextCompareView,
  doc: TextCompareView,
  folder: FolderCompareView,
  hex: HexCompareView,
  image: ImageCompareView,
  table: TableCompareView,
  merge: MergeCompareView,
  multi: MultiCompareView
}

const active = computed<Session | undefined>(() => sessions.active)
const viewComp = computed(() => (active.value ? viewMap[active.value.kind] : HomeView))
const activeKey = computed(() => active.value?.id ?? 'home')

const win = getCurrentWindow()

let unlistenResize: (() => void) | undefined
let unlistenDrop: (() => void) | undefined
let unlistenKey: ((e: KeyboardEvent) => void) | undefined
let unlistenCli: (() => void) | undefined

onMounted(async () => {
  sessions.ensureHome()
  history.load()
  try {
    meta.value = await appMeta()
    isWindows.value = meta.value.platform === 'windows'
  } catch {
    /* 浏览器预览：保持默认 */
  }
  isMaximized.value = await win.isMaximized()

  unlistenResize = await win.onResized(async () => {
    isMaximized.value = await win.isMaximized()
  })

  try {
    unlistenDrop = await getCurrentWebview().onDragDropEvent((event) => {
      const payload = event.payload as any
      if (payload.type === 'over') {
        dragging.value = true
      } else if (payload.type === 'drop') {
        dragging.value = false
        openPaths(payload.paths as string[])
      } else {
        dragging.value = false
      }
    })
  } catch {
    /* drag-drop unavailable */
  }

  // 右键菜单/命令行送进来的路径（事件 + 启动积压两条通道）
  try {
    unlistenCli = await listen<string[]>('cli-open', (e) => openPaths(e.payload || []))
  } catch {
    /* event unavailable */
  }
  try {
    const pending = await takeCliPaths()
    if (pending.length) openPaths(pending)
  } catch {
    /* 后端不可用（浏览器预览） */
  }

  try {
    const st = await shellMenuStatus()
    settings.setShellMenuRegistered(st.registered)
  } catch {
    /* ignore */
  }

  history.pruneMissing()

  unlistenKey = (e: KeyboardEvent) => {
    const ctrl = e.ctrlKey || e.metaKey
    if (!ctrl && e.key === 'F5') {
      e.preventDefault()
      bus.emit('refresh')
      return
    }
    if (e.altKey && (e.key === 'ArrowRight' || e.key === 'ArrowLeft')) {
      e.preventDefault()
      bus.emit(e.key === 'ArrowRight' ? 'copy-to-right' : 'copy-to-left')
      return
    }
    if (!ctrl) return
    if (e.key === 'w' || e.key === 'W') {
      e.preventDefault()
      if (active.value) closeSession(active.value.id)
    } else if (e.key === 't' || e.key === 'T') {
      e.preventDefault()
      sessions.add('text')
    } else if (e.key === 'o' || e.key === 'O') {
      e.preventDefault()
      onCommand(e.shiftKey ? 'open-folder' : 'open-file')
    } else if (e.key === 'Tab') {
      e.preventDefault()
      sessions.cycle(e.shiftKey ? -1 : 1)
    } else if (e.key === ',') {
      e.preventDefault()
      showSettings.value = true
    }
  }
  window.addEventListener('keydown', unlistenKey)
})

onUnmounted(() => {
  unlistenResize?.()
  unlistenDrop?.()
  unlistenCli?.()
  if (unlistenKey) window.removeEventListener('keydown', unlistenKey)
})

/* ---------------- 打开与自动识别 ---------------- */

function kindForView(kind: string): SessionKind {
  switch (kind) {
    case 'hex':
      return 'hex'
    case 'image':
      return 'image'
    case 'table':
      return 'table'
    case 'office':
    case 'pdf':
      return 'doc'
    case 'folder':
      return 'folder'
    default:
      return 'text'
  }
}

async function openPaths(paths: string[]) {
  const clean = (paths || []).filter(Boolean)
  if (!clean.length) return

  if (clean.length === 1) {
    try {
      const [info] = await detectPaths(clean)
      const kind = kindForView(info?.kind ?? 'text')
      const exist = sessions.findMatch(kind, { left: clean[0] })
      if (exist) sessions.select(exist.id)
      else sessions.add(kind, { left: clean[0] })
    } catch {
      sessions.add('text', { left: clean[0] })
    }
    return
  }

  if (clean.length >= 3) {
    const exist = sessions.findMatch('multi', { paths: clean })
    if (exist) sessions.select(exist.id)
    else sessions.add('multi', { paths: clean })
    return
  }

  const [a, b] = clean
  let kind: SessionKind = 'text'
  try {
    kind = (await detectPair(a, b)) as SessionKind
  } catch {
    kind = 'text'
  }
  const exist = sessions.findMatch(kind, { left: a, right: b })
  if (exist) sessions.select(exist.id)
  else sessions.add(kind, { left: a, right: b })
}

async function closeSession(id: string) {
  const s = sessions.items.find((x) => x.id === id)
  if (s?.dirty) {
    try {
      await ElMessageBox.confirm(t('merge.unsaved'), t('merge.center'), {
        confirmButtonText: t('common.close'),
        cancelButtonText: t('common.cancel'),
        type: 'warning'
      })
    } catch {
      return
    }
  }
  sessions.close(id)
}

/* ---------------- 历史记录 ---------------- */

let historyTimer: number | undefined
watch(
  () => sessions.items.map((s) => `${s.id}|${s.kind}|${s.left ?? ''}|${s.right ?? ''}|${s.center ?? ''}|${(s.paths || []).length}`).join(';'),
  () => {
    window.clearTimeout(historyTimer)
    historyTimer = window.setTimeout(() => {
      for (const s of sessions.items) {
        if (s.kind === 'home') continue
        if (s.kind === 'multi') {
          if (!s.paths?.length) continue
          history.record({
            kind: s.kind,
            left: s.paths[0],
            paths: s.paths,
            title: `${s.paths.length} 个文件`
          })
          continue
        }
        if (!s.left && !s.center) continue
        history.record({
          kind: s.kind,
          left: s.left ?? '',
          right: s.right,
          center: s.center,
          title: s.title
        })
      }
    }, 900)
  }
)

async function openHistory(item: any) {
  if (item.kind === 'multi' && item.paths?.length) {
    sessions.add('multi', { paths: item.paths })
    return
  }
  await openPaths([item.left, item.right, item.center].filter(Boolean))
}

/* ---------------- 命令分发 ---------------- */

async function onCommand(cmd: string, payload?: any) {
  switch (cmd) {
    case 'new-text':
    case 'new-folder':
    case 'new-hex':
    case 'new-image':
    case 'new-table':
    case 'new-merge':
      sessions.add(cmd.slice(4) as SessionKind)
      break
    case 'new-multi': {
      const files = await pickFiles(t('multi.pick'))
      if (files.length >= 2) sessions.add('multi', { paths: files })
      break
    }
    case 'open-file': {
      const p = await pickFile(t('menu.openFile'))
      if (p) await openPaths([p])
      break
    }
    case 'open-folder': {
      const p = await pickFolder(t('menu.openFolder'))
      if (p) await openPaths([p])
      break
    }
    case 'history': {
      sessions.select(sessions.items.find((s) => s.kind === 'home')?.id ?? '')
      break
    }
    case 'close-tab':
      if (active.value) closeSession(active.value.id)
      break
    case 'close-others':
      if (active.value) sessions.closeOthers(active.value.id)
      break
    case 'close-all':
      sessions.closeAll()
      break
    case 'quit':
      await win.close()
      break
    case 'theme-light':
      settings.setTheme('light')
      break
    case 'theme-dark':
      settings.setTheme('dark')
      break
    case 'theme-system':
      settings.setTheme('system')
      break
    case 'theme-cycle':
      settings.setTheme(settings.resolvedTheme === 'dark' ? 'light' : 'dark')
      break
    case 'lang-zh':
      settings.setLocale('zh-CN')
      break
    case 'lang-en':
      settings.setLocale('en-US')
      break
    case 'lang':
      settings.setLocale(payload)
      break
    case 'lang-toggle':
      settings.setLocale(settings.locale === 'zh-CN' ? 'en-US' : 'zh-CN')
      break
    case 'settings':
      showSettings.value = true
      break
    case 'rules':
      showRules.value = true
      break
    case 'remote':
    case 'remote-folder':
      remoteFolderMode.value = cmd === 'remote-folder'
      showRemote.value = true
      break
    case 'about':
      if (!meta.value) meta.value = await appMeta()
      showAbout.value = true
      break
    case 'font-larger':
      settings.setFontSize(settings.fontSize + 1)
      break
    case 'font-smaller':
      settings.setFontSize(settings.fontSize - 1)
      break
    case 'toggle-syntax':
      settings.setSyntax(!settings.syntax)
      break
    case 'next-tab':
      sessions.cycle(1)
      break
    case 'prev-tab':
      sessions.cycle(-1)
      break
    case 'shell-menu':
      await toggleShellMenu()
      break
    case 'copy-left-path':
      if (active.value?.left) copyText(active.value.left)
      break
    case 'copy-right-path':
      if (active.value?.right) copyText(active.value.right)
      break
    case 'copy-to-right':
    case 'copy-to-left':
    case 'refresh':
    case 'swap':
    case 'toggle-only-diff':
    case 'search':
      bus.emit(cmd)
      break
  }
}

function copyText(text: string) {
  navigator.clipboard.writeText(text).then(
    () => ElMessage.success(t('common.copy')),
    () => ElMessage.error(t('common.error'))
  )
}

async function toggleShellMenu() {
  try {
    const next = !settings.shellMenuRegistered
    const on = await shellMenuSet(next)
    settings.setShellMenuRegistered(on)
    ElMessage.success(on ? t('settings.shellOn') : t('settings.shellOff'))
  } catch (e: any) {
    ElMessage.error(String(e?.message ?? e))
  }
}

async function startResize(e: MouseEvent, dir: string) {
  e.preventDefault()
  await (getCurrentWebviewWindow() as any).startResizeDragging(dir)
}

const handles = [
  { cls: 'rz rz-n', dir: 'North' },
  { cls: 'rz rz-s', dir: 'South' },
  { cls: 'rz rz-w', dir: 'West' },
  { cls: 'rz rz-e', dir: 'East' },
  { cls: 'rz rz-nw', dir: 'NorthWest' },
  { cls: 'rz rz-ne', dir: 'NorthEast' },
  { cls: 'rz rz-sw', dir: 'SouthWest' },
  { cls: 'rz rz-se', dir: 'SouthEast' }
]

const folderDefaults: FolderOptions = {
  recursive: true,
  compareMode: 'sizeTime',
  filters: [],
  showHidden: false,
  ignoreCaseNames: false
}
</script>

<template>
  <div class="app-root" :class="{ maximized: isMaximized }">
    <div v-for="h in handles" :key="h.dir" :class="h.cls" @mousedown="startResize($event, h.dir)" />

    <div class="app-shell">
      <TitleBar :maximized="isMaximized" :shell-menu-available="isWindows" @command="onCommand" />

      <TabBar @close="closeSession" @command="onCommand" @new="onCommand" />

      <div class="workarea">
        <KeepAlive :max="14">
          <component :is="viewComp" :key="activeKey" :session="active" @open-history="openHistory" />
        </KeepAlive>
      </div>

      <StatusBar />
    </div>

    <!-- drag & drop overlay -->
    <transition name="fade">
      <div v-if="dragging" class="drop-overlay">
        <div class="drop-card">
          <el-icon :size="34"><UploadFilled /></el-icon>
          <div class="dt">{{ t('home.dropHint') }}</div>
          <div class="ds">{{ t('home.dropSupport') }}</div>
        </div>
      </div>
    </transition>

    <!-- about -->
    <el-dialog v-model="showAbout" :title="t('about.title')" width="400px" align-center>
      <div class="about-body">
        <img src="./assets/logo.png" alt="logo" class="about-logo" />
        <div class="about-name">Comparer</div>
        <div class="about-desc">{{ t('about.desc') }}</div>
        <div class="about-rows">
          <div><span>{{ t('about.version') }}</span><b>{{ meta?.version ?? '0.1.0' }}</b></div>
          <div><span>{{ t('about.platform') }}</span><b>{{ meta?.platform }} / {{ meta?.arch }}</b></div>
          <div><span>Tauri</span><b>{{ meta?.tauri }}</b></div>
        </div>
        <div class="about-powered">{{ t('about.powered') }}</div>
      </div>
    </el-dialog>

    <RulesDialog v-model="showRules" />
    <RemoteDialog v-model="showRemote" :folder="remoteFolderMode" @compare="openPaths" />

    <!-- settings -->
    <el-dialog v-model="showSettings" :title="t('menu.settings')" width="460px" align-center>
      <div class="settings-body">
        <div class="set-group">{{ t('settings.appearance') }}</div>
        <div class="set-row">
          <span>{{ t('settings.theme') }}</span>
          <el-radio-group :model-value="settings.theme" size="small" @update:model-value="settings.setTheme($event as any)">
            <el-radio-button value="light">{{ t('menu.themeLight') }}</el-radio-button>
            <el-radio-button value="dark">{{ t('menu.themeDark') }}</el-radio-button>
            <el-radio-button value="system">{{ t('menu.themeSystem') }}</el-radio-button>
          </el-radio-group>
        </div>
        <div class="set-row">
          <span>{{ t('settings.language') }}</span>
          <el-radio-group :model-value="settings.locale" size="small" @update:model-value="settings.setLocale($event as any)">
            <el-radio-button value="zh-CN">简体中文</el-radio-button>
            <el-radio-button value="en-US">English</el-radio-button>
          </el-radio-group>
        </div>
        <div class="set-group">{{ t('settings.editor') }}</div>
        <div class="set-row">
          <span>{{ t('settings.fontSize') }}</span>
          <el-slider
            :model-value="settings.fontSize"
            :min="10"
            :max="20"
            :step="0.5"
            style="width: 190px"
            @update:model-value="settings.setFontSize(Number($event))"
          />
        </div>
        <div class="set-row">
          <span>{{ t('menu.syntax') }}</span>
          <el-switch :model-value="settings.syntax" @update:model-value="settings.setSyntax($event as boolean)" />
        </div>
        <template v-if="isWindows">
          <div class="set-group">{{ t('settings.integration') }}</div>
          <div class="set-row">
            <span>{{ t('settings.shellMenu') }}</span>
            <el-switch :model-value="settings.shellMenuRegistered" @update:model-value="toggleShellMenu" />
          </div>
          <div class="set-hint">{{ t('settings.shellMenuHint') }}</div>
        </template>
      </div>
    </el-dialog>
  </div>
</template>

<style scoped>
.drop-overlay {
  position: fixed;
  inset: 0;
  background: rgba(10, 20, 34, 0.42);
  backdrop-filter: blur(2px);
  display: grid;
  place-items: center;
  z-index: 999;
}
.drop-card {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 8px;
  padding: 34px 46px;
  border-radius: 16px;
  border: 1.5px dashed var(--accent);
  background: var(--bg-surface);
  color: var(--accent);
  box-shadow: var(--shadow-pop);
}
.drop-card .dt {
  font-size: 14px;
  font-weight: 600;
  color: var(--text-1);
}
.drop-card .ds {
  font-size: 11.5px;
  color: var(--text-3);
}

.about-body {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 8px;
  padding: 4px 0 10px;
}
.about-logo {
  width: 62px;
  height: 62px;
  border-radius: 15px;
}
.about-name {
  font-size: 17px;
  font-weight: 700;
}
.about-desc {
  font-size: 12px;
  color: var(--text-3);
  text-align: center;
  max-width: 300px;
}
.about-rows {
  width: 100%;
  margin-top: 8px;
  border-top: 1px solid var(--border);
  padding-top: 10px;
  display: flex;
  flex-direction: column;
  gap: 6px;
}
.about-rows > div {
  display: flex;
  justify-content: space-between;
  font-size: 12px;
  color: var(--text-3);
}
.about-rows b {
  color: var(--text-1);
  font-weight: 500;
  font-family: var(--font-mono);
  font-size: 11.5px;
}
.about-powered {
  font-size: 11px;
  color: var(--text-3);
  letter-spacing: 0.4px;
}

.settings-body {
  display: flex;
  flex-direction: column;
  gap: 12px;
}
.set-group {
  font-size: 11px;
  font-weight: 700;
  letter-spacing: 0.6px;
  text-transform: uppercase;
  color: var(--text-3);
  margin-top: 4px;
}
.set-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  font-size: 12.5px;
  color: var(--text-1);
}
.set-hint {
  font-size: 11px;
  color: var(--text-3);
  line-height: 1.5;
}
</style>
