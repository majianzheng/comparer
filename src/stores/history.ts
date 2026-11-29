import { defineStore } from 'pinia'
import { pathsExist } from '@/api'
import type { SessionKind } from './sessions'

export interface HistoryEntry {
  id: string
  kind: SessionKind
  left: string
  right?: string
  center?: string
  paths?: string[]
  title: string
  at: number
  count: number
}

const KEY = 'comparer.history'
const MAX = 60

function baseName(p?: string) {
  if (!p) return ''
  const parts = p.replace(/[\\/]+$/, '').split(/[\\/]/)
  return parts[parts.length - 1] || p
}

export function entryTitle(kind: SessionKind, left?: string, right?: string, center?: string, n?: number): string {
  if (kind === 'multi') return `${n ?? 0} 个文件`
  if (kind === 'merge') return `${baseName(left)} ⇄ ${baseName(center)} ⇄ ${baseName(right)}`
  const l = baseName(left)
  const r = baseName(right)
  if (l && r && l !== r) return `${l} ↔ ${r}`
  return l || r || baseName(center) || ''
}

function keyOf(e: { kind: string; left?: string; right?: string; center?: string }) {
  return `${e.kind}|${e.left ?? ''}|${e.right ?? ''}|${e.center ?? ''}`
}

export const useHistory = defineStore('history', {
  state: () => ({
    items: [] as HistoryEntry[],
    pruned: false
  }),
  getters: {
    count: (s) => s.items.length
  },
  actions: {
    load() {
      try {
        const raw = localStorage.getItem(KEY)
        const list = raw ? JSON.parse(raw) : []
        this.items = Array.isArray(list) ? list : []
      } catch {
        this.items = []
      }
    },
    persist() {
      try {
        localStorage.setItem(KEY, JSON.stringify(this.items))
      } catch {
        /* ignore */
      }
    },
    record(entry: Omit<HistoryEntry, 'id' | 'at' | 'count'> & { at?: number }) {
      const key = keyOf(entry)
      const prev = this.items.find((i) => keyOf(i) === key)
      const next: HistoryEntry = {
        ...entry,
        id: prev?.id ?? `${Date.now().toString(36)}${Math.random().toString(36).slice(2, 6)}`,
        at: Date.now(),
        count: (prev?.count ?? 0) + 1
      }
      this.items = [next, ...this.items.filter((i) => keyOf(i) !== key)].slice(0, MAX)
      this.persist()
    },
    remove(id: string) {
      this.items = this.items.filter((i) => i.id !== id)
      this.persist()
    },
    clear() {
      this.items = []
      this.persist()
    },
    /** 丢掉路径已经不存在的记录（删除的目录/文件不再出现在历史里）。 */
    async pruneMissing() {
      if (this.pruned || this.items.length === 0) return
      this.pruned = true
      const paths: string[] = []
      const map: number[][] = []
      for (const it of this.items) {
        const own = it.kind === 'multi' && it.paths?.length ? it.paths : [it.left, it.right, it.center].filter(Boolean) as string[]
        map.push(own.map((_, i) => paths.length + i))
        paths.push(...own)
      }
      try {
        const flags = await pathsExist(paths)
        const alive = this.items.filter((_, idx) => map[idx].every((pi) => flags[pi]))
        if (alive.length !== this.items.length) {
          this.items = alive
          this.persist()
        }
      } catch {
        /* 后端不可用时不阻塞 */
      }
    }
  }
})
