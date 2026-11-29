import { createApp } from 'vue'
import { createPinia } from 'pinia'
import ElementPlus from 'element-plus'
import * as ElIcons from '@element-plus/icons-vue'
import 'element-plus/dist/index.css'
import 'element-plus/theme-chalk/dark/css-vars.css'

import './styles/theme.css'
import './styles/global.css'
import './styles/compare.css'

import i18n from './i18n'
import { useSettings } from './stores/settings'

async function boot() {
  // Browser preview (no Tauri runtime): install a small stub so the UI can be
  // inspected with plain `vite`. Never loaded inside the real app.
  if (!('__TAURI_INTERNALS__' in window)) {
    const { installPreview } = await import('./dev/preview')
    installPreview()
  }

  const { default: App } = await import('./App.vue')

  const app = createApp(App)
  const pinia = createPinia()

  app.use(pinia)
  app.use(i18n)
  app.use(ElementPlus)

  for (const [name, comp] of Object.entries(ElIcons)) {
    app.component(name, comp as any)
  }

  useSettings().init()
  app.mount('#app')
}

void boot()
