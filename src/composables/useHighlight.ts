import hljs from 'highlight.js/lib/core'
import bash from 'highlight.js/lib/languages/bash'
import cpp from 'highlight.js/lib/languages/cpp'
import csharp from 'highlight.js/lib/languages/csharp'
import css from 'highlight.js/lib/languages/css'
import go from 'highlight.js/lib/languages/go'
import java from 'highlight.js/lib/languages/java'
import javascript from 'highlight.js/lib/languages/javascript'
import json from 'highlight.js/lib/languages/json'
import kotlin from 'highlight.js/lib/languages/kotlin'
import markdown from 'highlight.js/lib/languages/markdown'
import python from 'highlight.js/lib/languages/python'
import rust from 'highlight.js/lib/languages/rust'
import sql from 'highlight.js/lib/languages/sql'
import typescript from 'highlight.js/lib/languages/typescript'
import xml from 'highlight.js/lib/languages/xml'
import yaml from 'highlight.js/lib/languages/yaml'

const LANGS: Record<string, any> = {
  bash,
  cpp,
  csharp,
  css,
  go,
  java,
  javascript,
  json,
  kotlin,
  markdown,
  python,
  rust,
  sql,
  typescript,
  xml,
  yaml
}

for (const [name, def] of Object.entries(LANGS)) {
  hljs.registerLanguage(name, def)
}

const EXT_LANG: Record<string, string> = {
  js: 'javascript',
  mjs: 'javascript',
  cjs: 'javascript',
  jsx: 'javascript',
  ts: 'typescript',
  tsx: 'typescript',
  vue: 'xml',
  html: 'xml',
  htm: 'xml',
  xml: 'xml',
  svg: 'xml',
  css: 'css',
  scss: 'css',
  less: 'css',
  json: 'json',
  jsonc: 'json',
  rs: 'rust',
  go: 'go',
  py: 'python',
  java: 'java',
  kt: 'kotlin',
  cs: 'csharp',
  c: 'cpp',
  h: 'cpp',
  cc: 'cpp',
  cpp: 'cpp',
  hpp: 'cpp',
  sh: 'bash',
  bash: 'bash',
  zsh: 'bash',
  bat: 'bash',
  ps1: 'bash',
  sql: 'sql',
  yml: 'yaml',
  yaml: 'yaml',
  md: 'markdown',
  markdown: 'markdown',
  toml: 'yaml',
  ini: 'yaml',
  conf: 'yaml'
}

export function langForFile(name?: string): string | null {
  if (!name) return null
  // 「foo.rs (Rust)」这种带说明的名字，取第一段
  const base = name.split(' (')[0]
  const ext = base.split('.').pop()?.toLowerCase() || ''
  return EXT_LANG[ext] ?? null
}

export interface SynRange {
  s: number
  e: number
  c: string
}

const rangeCache = new Map<string, SynRange[]>()

function tokenize(text: string, lang: string): SynRange[] {
  const key = `${lang}\u0000${text}`
  const hit = rangeCache.get(key)
  if (hit) return hit

  let html = ''
  try {
    html = hljs.highlight(text, { language: lang, ignoreIllegals: true }).value
  } catch {
    rangeCache.set(key, [])
    return []
  }

  // hljs 输出的 HTML 里只有 span + 转义文本，用模板元素解析后按字符偏移收集
  const host = document.createElement('div')
  host.innerHTML = html
  const out: SynRange[] = []
  const pos = { v: 0 }
  const walk = (node: Node, cls: string | null) => {
    node.childNodes.forEach((child) => {
      if (child.nodeType === Node.TEXT_NODE) {
        const t = child.textContent || ''
        if (t.length) {
          if (cls) out.push({ s: pos.v, e: pos.v + t.length, c: cls })
          pos.v += t.length
        }
      } else if (child.nodeType === Node.ELEMENT_NODE) {
        const el = child as HTMLElement
        walk(el, el.className || cls)
      }
    })
  }
  walk(host, null)

  if (rangeCache.size > 4000) rangeCache.clear()
  rangeCache.set(key, out)
  return out
}

export interface PlainSeg {
  t: string
  h: boolean
  c?: string
}

/** 把行内差异段和语法着色段合并成一份渲染段。 */
export function decorate(text: string, segs: PlainSeg[], lang: string | null): PlainSeg[] {
  if (!lang || !text) return segs
  const ranges = tokenize(text, lang)
  if (!ranges.length) return segs

  const out: PlainSeg[] = []
  let pos = 0
  for (const seg of segs) {
    const s0 = pos
    const s1 = pos + seg.t.length
    pos = s1
    let cur = s0
    for (const r of ranges) {
      if (r.e <= s0 || r.s >= s1) continue
      const start = Math.max(r.s, cur)
      if (start > cur) out.push({ t: text.slice(cur, start), h: seg.h })
      const end = Math.min(r.e, s1)
      if (end > start) out.push({ t: text.slice(start, end), h: seg.h, c: `hljs ${r.c}` })
      cur = Math.max(cur, end)
      if (cur >= s1) break
    }
    if (cur < s1) out.push({ t: text.slice(cur, s1), h: seg.h })
  }
  return out
}
