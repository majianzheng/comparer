import { defineStore } from 'pinia'
import { setI18nLocale, type Locale } from '@/i18n'

export type ThemeMode = 'light' | 'dark' | 'system'

export interface RecentItem {
  kind: 'text' | 'folder' | 'hex' | 'image' | 'table' | 'merge'
  left: string
  right?: string
  center?: string
  at: number
}

interface SettingsState {
  theme: ThemeMode
  locale: Locale
  fontSize: number
  showWhitespace: boolean
  tabWidth: number
  syntax: boolean
  /** 新建文本/文档比较时的默认规则 */
  rulesIgnoreWhitespace: boolean
  rulesIgnoreCase: boolean
  /** 新建文件夹比较时的默认规则与过滤器 */
  folderFilters: string
  folderCompareMode: 'sizeTime' | 'size' | 'content'
  folderShowHidden: boolean
  folderIgnoreCaseNames: boolean
  /** 右键菜单是否已注册（运行时从后端读取，不持久化） */
  shellMenuRegistered: boolean
  recent: RecentItem[]
}

const KEY = 'comparer.settings'

function load(): Partial<SettingsState> {
  try {
    return JSON.parse(localStorage.getItem(KEY) || '{}')
  } catch {
    return {}
  }
}

export const useSettings = defineStore('settings', {
  state: (): SettingsState => {
    const saved = load()
    return {
      theme: saved.theme ?? 'light',
      locale: saved.locale ?? (navigator.language.toLowerCase().startsWith('zh') ? 'zh-CN' : 'en-US'),
      fontSize: saved.fontSize ?? 12.5,
      showWhitespace: saved.showWhitespace ?? false,
      tabWidth: saved.tabWidth ?? 4,
      syntax: saved.syntax ?? true,
      rulesIgnoreWhitespace: saved.rulesIgnoreWhitespace ?? false,
      rulesIgnoreCase: saved.rulesIgnoreCase ?? false,
      folderFilters: saved.folderFilters ?? '*.tmp, *.bak, .git, node_modules, Thumbs.db',
      folderCompareMode: saved.folderCompareMode ?? 'sizeTime',
      folderShowHidden: saved.folderShowHidden ?? false,
      folderIgnoreCaseNames: saved.folderIgnoreCaseNames ?? false,
      shellMenuRegistered: false,
      recent: saved.recent ?? []
    }
  },
  getters: {
    resolvedTheme(state): 'light' | 'dark' {
      if (state.theme === 'system') {
        return window.matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light'
      }
      return state.theme
    }
  },
  actions: {
    init() {
      this.applyTheme()
      setI18nLocale(this.locale)
      this.applyFont()
      window.matchMedia('(prefers-color-scheme: dark)').addEventListener('change', () => {
        if (this.theme === 'system') this.applyTheme()
      })
    },
    applyTheme() {
      const resolved = this.resolvedTheme
      const root = document.documentElement
      root.setAttribute('data-theme', resolved)
      root.classList.toggle('dark', resolved === 'dark')
      this.persist()
    },
    applyFont() {
      document.documentElement.style.setProperty('--app-font-size', `${this.fontSize}px`)
      this.persist()
    },
    setTheme(theme: ThemeMode) {
      this.theme = theme
      this.applyTheme()
    },
    setLocale(locale: Locale) {
      this.locale = locale
      setI18nLocale(locale)
      this.persist()
    },
    setShellMenuRegistered(on: boolean) {
      this.shellMenuRegistered = on
    },
    setSyntax(on: boolean) {
      this.syntax = on
      this.persist()
    },
    setShowWhitespace(on: boolean) {
      this.showWhitespace = on
      this.persist()
    },
    /** 「比较规则与过滤器」对话框保存 */
    setRules(patch: {
      ignoreWhitespace?: boolean
      ignoreCase?: boolean
      filters?: string
      compareMode?: 'sizeTime' | 'size' | 'content'
      showHidden?: boolean
      ignoreCaseNames?: boolean
    }) {
      if (patch.ignoreWhitespace !== undefined) this.rulesIgnoreWhitespace = patch.ignoreWhitespace
      if (patch.ignoreCase !== undefined) this.rulesIgnoreCase = patch.ignoreCase
      if (patch.filters !== undefined) this.folderFilters = patch.filters
      if (patch.compareMode !== undefined) this.folderCompareMode = patch.compareMode
      if (patch.showHidden !== undefined) this.folderShowHidden = patch.showHidden
      if (patch.ignoreCaseNames !== undefined) this.folderIgnoreCaseNames = patch.ignoreCaseNames
      this.persist()
    },
    setFontSize(size: number) {
      this.fontSize = Math.min(24, Math.max(9, size))
      this.applyFont()
    },
    pushRecent(item: Omit<RecentItem, 'at'>) {
      const key = `${item.kind}|${item.left}|${item.right ?? ''}|${item.center ?? ''}`
      this.recent = [
        { ...item, at: Date.now() },
        ...this.recent.filter((r) => `${r.kind}|${r.left}|${r.right ?? ''}|${r.center ?? ''}` !== key)
      ].slice(0, 8)
      this.persist()
    },
    clearRecent() {
      this.recent = []
      this.persist()
    },
    persist() {
      const {
        theme,
        locale,
        fontSize,
        showWhitespace,
        tabWidth,
        syntax,
        rulesIgnoreWhitespace,
        rulesIgnoreCase,
        folderFilters,
        folderCompareMode,
        folderShowHidden,
        folderIgnoreCaseNames,
        recent
      } = this
      localStorage.setItem(
        KEY,
        JSON.stringify({
          theme,
          locale,
          fontSize,
          showWhitespace,
          tabWidth,
          syntax,
          rulesIgnoreWhitespace,
          rulesIgnoreCase,
          folderFilters,
          folderCompareMode,
          folderShowHidden,
          folderIgnoreCaseNames,
          recent
        })
      )
    }
  }
})
