import { createI18n } from 'vue-i18n'
import zhCN from './zh-CN'
import enUS from './en-US'

export const SUPPORTED_LOCALES = [
  { value: 'zh-CN', label: '简体中文' },
  { value: 'en-US', label: 'English' }
]

export type Locale = 'zh-CN' | 'en-US'

function initialLocale(): Locale {
  try {
    const raw = localStorage.getItem('comparer.settings')
    if (raw) {
      const s = JSON.parse(raw)
      if (s.locale === 'zh-CN' || s.locale === 'en-US') return s.locale
    }
  } catch {
    /* ignore */
  }
  return navigator.language.toLowerCase().startsWith('zh') ? 'zh-CN' : 'en-US'
}

const i18n = createI18n({
  legacy: false,
  globalInjection: true,
  locale: initialLocale(),
  fallbackLocale: 'en-US',
  messages: { 'zh-CN': zhCN, 'en-US': enUS }
})

export function setI18nLocale(locale: Locale) {
  i18n.global.locale.value = locale
  document.documentElement.setAttribute('lang', locale)
}

export default i18n
