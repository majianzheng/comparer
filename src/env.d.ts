/// <reference types="vite/client" />

declare module '*.vue' {
  import type { DefineComponent } from 'vue'
  const component: DefineComponent<{}, {}, any>
  export default component
}

// highlight.js 的语言包没有独立类型声明（只有 lib/*.d.ts 的主入口）
declare module 'highlight.js/lib/languages/*' {
  const language: any
  export default language
}
