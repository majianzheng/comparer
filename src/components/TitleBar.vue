<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { getCurrentWindow } from '@tauri-apps/api/window'
import { useSettings } from '@/stores/settings'
import logo from '@/assets/logo.png'

const props = defineProps<{ maximized: boolean; shellMenuAvailable?: boolean }>()
const emit = defineEmits<{ (e: 'command', cmd: string, payload?: any): void }>()
const { t } = useI18n()
const settings = useSettings()
const win = getCurrentWindow()

const isDark = computed(() => settings.resolvedTheme === 'dark')

interface MenuItem {
  cmd?: string
  label?: string
  icon?: string
  shortcut?: string
  disabled?: boolean
  active?: boolean
  divider?: boolean
  payload?: any
  hotkey?: string
}

interface MenuGroup {
  key: string
  label: string
  mnemonic: string
  items: MenuItem[]
}

function send(cmd: string, payload?: any) {
  emit('command', cmd, payload)
}

const menus = computed<MenuGroup[]>(() => [
  {
    key: 'file',
    label: t('menu.file'),
    mnemonic: 'F',
    items: [
      { cmd: 'new-text', label: t('menu.newText'), icon: 'Document', shortcut: 'Ctrl+T' },
      { cmd: 'new-folder', label: t('menu.newFolder'), icon: 'Folder' },
      { cmd: 'new-hex', label: t('menu.newHex'), icon: 'Grid' },
      { cmd: 'new-image', label: t('menu.newImage'), icon: 'Picture' },
      { cmd: 'new-table', label: t('menu.newTable'), icon: 'Tickets' },
      { cmd: 'new-merge', label: t('menu.newMerge'), icon: 'Share' },
      { cmd: 'new-multi', label: t('menu.newMulti'), icon: 'Files' },
      { divider: true },
      { cmd: 'open-file', label: t('menu.openFile'), icon: 'DocumentAdd', shortcut: 'Ctrl+O' },
      { cmd: 'open-folder', label: t('menu.openFolder'), icon: 'FolderOpened', shortcut: 'Ctrl+Shift+O' },
      { divider: true },
      { cmd: 'history', label: t('menu.history'), icon: 'Clock' },
      { divider: true },
      { cmd: 'close-tab', label: t('menu.closeTab'), shortcut: 'Ctrl+W' },
      { cmd: 'close-all', label: t('menu.closeAll') },
      { divider: true },
      { cmd: 'quit', label: t('menu.quit'), shortcut: 'Alt+F4' }
    ]
  },
  {
    key: 'edit',
    label: t('menu.edit'),
    mnemonic: 'E',
    items: [
      { cmd: 'edit-undo', label: t('menu.undo'), shortcut: 'Ctrl+Z', disabled: true },
      { cmd: 'edit-redo', label: t('menu.redo'), shortcut: 'Ctrl+Y', disabled: true },
      { divider: true },
      { cmd: 'copy-to-right', label: t('menu.copyToRight'), icon: 'Right', shortcut: 'Alt+→' },
      { cmd: 'copy-to-left', label: t('menu.copyToLeft'), icon: 'Back', shortcut: 'Alt+←' },
      { divider: true },
      { cmd: 'copy-left-path', label: t('menu.copyLeftPath') },
      { cmd: 'copy-right-path', label: t('menu.copyRightPath') },
      { divider: true },
      { cmd: 'find', label: t('menu.find'), shortcut: 'Ctrl+F', disabled: true }
    ]
  },
  {
    key: 'view',
    label: t('menu.view'),
    mnemonic: 'V',
    items: [
      { cmd: 'theme-light', label: t('menu.themeLight'), active: settings.theme === 'light' },
      { cmd: 'theme-dark', label: t('menu.themeDark'), active: settings.theme === 'dark' },
      { cmd: 'theme-system', label: t('menu.themeSystem'), active: settings.theme === 'system' },
      { divider: true },
      { cmd: 'font-larger', label: t('menu.fontLarger'), shortcut: 'Ctrl++' },
      { cmd: 'font-smaller', label: t('menu.fontSmaller'), shortcut: 'Ctrl+-' },
      { divider: true },
      {
        cmd: 'toggle-syntax',
        label: t('menu.syntax'),
        icon: 'Cpu',
        active: settings.syntax
      },
      { cmd: 'toggle-only-diff', label: t('menu.onlyDiff'), icon: 'Filter' },
      { divider: true },
      { cmd: 'lang-zh', label: '简体中文', active: settings.locale === 'zh-CN' },
      { cmd: 'lang-en', label: 'English', active: settings.locale === 'en-US' }
    ]
  },
  {
    key: 'session',
    label: t('menu.session'),
    mnemonic: 'S',
    items: [
      { cmd: 'next-tab', label: t('menu.nextTab'), shortcut: 'Ctrl+Tab' },
      { cmd: 'prev-tab', label: t('menu.prevTab'), shortcut: 'Ctrl+Shift+Tab' },
      { divider: true },
      { cmd: 'refresh', label: t('menu.refresh'), icon: 'Refresh', shortcut: 'F5' },
      { cmd: 'swap', label: t('menu.swapSides'), icon: 'Switch', shortcut: 'Ctrl+U' },
      { divider: true },
      { cmd: 'close-others', label: t('menu.closeOthers') },
      { cmd: 'close-all', label: t('menu.closeAll') }
    ]
  },
  {
    key: 'tools',
    label: t('menu.tools'),
    mnemonic: 'T',
    items: [
      { cmd: 'settings', label: t('menu.settings'), icon: 'Setting', shortcut: 'Ctrl+,' },
      {
        cmd: 'shell-menu',
        label: t('menu.shellMenu'),
        icon: 'Menu',
        active: shellOn.value,
        disabled: props.shellMenuAvailable === false
      },
      { divider: true },
      { cmd: 'remote', label: t('menu.remote'), icon: 'Connection' },
      { cmd: 'remote-folder', label: t('menu.remoteFolder'), icon: 'Folder' },
      { cmd: 'rules', label: t('menu.rules'), icon: 'SetUp' },
      { divider: true },
      { cmd: 'check-update', label: t('menu.checkUpdate'), disabled: true }
    ]
  },
  {
    key: 'help',
    label: t('menu.help'),
    mnemonic: 'H',
    items: [
      { cmd: 'shortcuts', label: t('menu.shortcuts'), shortcut: 'F1', disabled: true },
      { cmd: 'about', label: t('menu.about'), icon: 'InfoFilled' }
    ]
  }
])

// 右键菜单是否已注册（由 App 初始化后写入）
const shellOn = computed(() => settings.shellMenuRegistered)

async function minimize() {
  await win.minimize()
}
async function toggleMax() {
  if (props.maximized) await win.unmaximize()
  else await win.maximize()
}
async function closeWin() {
  await win.close()
}
</script>

<template>
  <header class="titlebar" data-tauri-drag-region>
    <div class="brand" data-tauri-drag-region>
      <img class="brand-logo" :src="logo" alt="Comparer" draggable="false" />
      <div class="brand-name" data-tauri-drag-region>
        Comparer<span>{{ t('app.tagline') }}</span>
      </div>
    </div>

    <div class="tb-divider" />

    <nav class="menu-strip">
      <el-dropdown
        v-for="m in menus"
        :key="m.key"
        trigger="click"
        placement="bottom-start"
        popper-class="app-menu-popper"
        :show-timeout="0"
        :hide-timeout="80"
        @command="(c: any) => send(c)"
      >
        <button class="menu-item">{{ m.label }}<span class="mnemonic">({{ m.mnemonic }})</span></button>
        <template #dropdown>
          <el-dropdown-menu>
            <template v-for="(it, idx) in m.items" :key="idx">
              <el-dropdown-item v-if="it.divider" divided :disabled="true" class="menu-sep" />
              <el-dropdown-item
                v-else
                :command="it.cmd"
                :disabled="it.disabled"
                :class="{ 'is-active': it.active }"
              >
                <span class="menu-item-icon">
                  <el-icon v-if="it.icon"><component :is="it.icon" /></el-icon>
                </span>
                <span class="menu-label">{{ it.label }}</span>
                <span v-if="it.active" class="menu-check">✓</span>
                <span v-if="it.shortcut" class="menu-shortcut">{{ it.shortcut }}</span>
              </el-dropdown-item>
            </template>
          </el-dropdown-menu>
        </template>
      </el-dropdown>
    </nav>

    <div class="tb-spacer" data-tauri-drag-region />

    <div class="tb-tools">
      <button class="icon-btn" :title="t('menu.theme')" @click="send('theme-cycle')">
        <el-icon :size="15"><Moon v-if="!isDark" /><Sunny v-else /></el-icon>
      </button>
      <button class="icon-btn" :title="t('menu.language')" @click="send('lang-toggle')">
        <span class="lang-btn">{{ settings.locale === 'zh-CN' ? '中' : 'EN' }}</span>
      </button>
      <button class="icon-btn" :title="t('menu.settings')" @click="send('settings')">
        <el-icon :size="15"><Setting /></el-icon>
      </button>
    </div>

    <div class="wc-group">
      <button class="wc" :title="t('common.minimize')" @click="minimize">
        <el-icon :size="14"><Minus /></el-icon>
      </button>
      <button class="wc" :title="maximized ? t('common.restore') : t('common.maximize')" @click="toggleMax">
        <el-icon :size="12"><CopyDocument v-if="maximized" /><FullScreen v-else /></el-icon>
      </button>
      <button class="wc close" :title="t('common.close')" @click="closeWin">
        <el-icon :size="14"><Close /></el-icon>
      </button>
    </div>
  </header>
</template>

<style scoped>
.wc-group {
  display: flex;
  align-items: stretch;
  align-self: stretch;
  margin-left: 2px;
}
.lang-btn {
  font-size: 11.5px;
  font-weight: 600;
  line-height: 1;
}
:deep(.el-dropdown) {
  display: inline-flex;
}
:deep(.el-dropdown-menu__item.is-active) {
  color: var(--accent);
  background: var(--accent-soft);
}
:deep(.el-dropdown-menu__item.menu-sep) {
  height: 1px;
  min-height: 1px;
  padding: 0;
  margin: 4px 6px;
  background: var(--border);
  pointer-events: none;
}
.menu-label {
  flex: 1 1 auto;
}
.menu-check {
  font-size: 11px;
  color: var(--accent);
  margin-left: 8px;
}
</style>
