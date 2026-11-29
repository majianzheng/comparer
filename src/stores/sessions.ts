import { defineStore } from 'pinia'

export type SessionKind = 'home' | 'text' | 'folder' | 'hex' | 'image' | 'table' | 'merge' | 'doc' | 'multi'

export interface Session {
  id: string
  kind: SessionKind
  title: string
  left?: string
  right?: string
  center?: string
  /** multi：参与比较的文件列表 */
  paths?: string[]
  dirty?: boolean
}

let seq = 0
const uid = () => `s${Date.now().toString(36)}${(seq++).toString(36)}`
const STORE_KEY = 'comparer.sessions'

function baseName(p?: string) {
  if (!p) return ''
  const parts = p.replace(/[\\/]+$/, '').split(/[\\/]/)
  return parts[parts.length - 1] || p
}

export const useSessions = defineStore('sessions', {
  state: () => ({
    items: [] as Session[],
    activeId: '' as string,
    restored: false
  }),
  getters: {
    active(state): Session | undefined {
      return state.items.find((s) => s.id === state.activeId)
    },
    activeIndex(state): number {
      return state.items.findIndex((s) => s.id === state.activeId)
    }
  },
  actions: {
    ensureHome() {
      if (this.items.length > 0) return
      if (!this.restored) {
        this.restored = true
        if (this.tryRestore()) return
      }
      const s: Session = { id: uid(), kind: 'home', title: 'home' }
      this.items.push(s)
      this.activeId = s.id
      this.persist()
    },
    /** Reopen the tabs from the previous run, skipping any that vanished. */
    tryRestore(): boolean {
      try {
        const raw = localStorage.getItem(STORE_KEY)
        if (!raw) return false
        const data = JSON.parse(raw)
        const list: Partial<Session>[] = Array.isArray(data?.items) ? data.items : []
        for (const it of list) {
          if (!it.kind || it.kind === 'home') continue
          const s: Session = {
            id: uid(),
            kind: it.kind,
            title: '',
            left: it.left,
            right: it.right,
            center: it.center,
            paths: it.paths
          }
          s.title = this.makeTitle(s)
          this.items.push(s)
        }
        if (this.items.length === 0) return false
        const idx = Math.min(Math.max(0, Number(data?.active) || 0), this.items.length - 1)
        this.activeId = this.items[idx].id
        return true
      } catch {
        return false
      }
    },
    persist() {
      try {
        const tabs = this.items.filter((s) => s.kind !== 'home')
        const active = Math.max(0, tabs.findIndex((s) => s.id === this.activeId))
        localStorage.setItem(
          STORE_KEY,
          JSON.stringify({
            items: tabs.map((s) => ({
              kind: s.kind,
              left: s.left,
              right: s.right,
              center: s.center,
              paths: s.paths
            })),
            active
          })
        )
      } catch {
        /* storage may be unavailable */
      }
    },
    add(kind: SessionKind, payload: Partial<Session> = {}): Session {
      const s: Session = { id: uid(), kind, title: '', ...payload }
      s.title = payload.title || this.makeTitle(s)
      this.items.push(s)
      this.activeId = s.id
      this.persist()
      return s
    },
    makeTitle(s: Session): string {
      switch (s.kind) {
        case 'home':
          return ''
        case 'merge':
          return baseName(s.center) || ''
        case 'multi':
          return `${s.paths?.length ?? 0} 个文件`
        case 'doc': {
          const l = baseName(s.left)
          const r = baseName(s.right)
          if (l && r && l !== r) return `${l} ⇄ ${r}`
          return l || r || ''
        }
        default: {
          const l = baseName(s.left)
          const r = baseName(s.right)
          if (l && r && l !== r) return `${l} ↔ ${r}`
          return l || r || ''
        }
      }
    },
    /** 已经打开过同样的比较就复用标签，而不是再开一个。 */
    findMatch(kind: SessionKind, p: Partial<Session>): Session | undefined {
      return this.items.find(
        (s) =>
          s.kind === kind &&
          (s.left ?? '') === (p.left ?? '') &&
          (s.right ?? '') === (p.right ?? '') &&
          (s.center ?? '') === (p.center ?? '') &&
          JSON.stringify(s.paths ?? []) === JSON.stringify(p.paths ?? [])
      )
    },
    patch(id: string, payload: Partial<Session>) {
      const s = this.items.find((x) => x.id === id)
      if (!s) return
      Object.assign(s, payload)
      if (payload.left !== undefined || payload.right !== undefined || payload.center !== undefined) {
        s.title = this.makeTitle(s)
      }
      this.persist()
    },
    select(id: string) {
      this.activeId = id
      this.persist()
    },
    close(id: string) {
      const idx = this.items.findIndex((s) => s.id === id)
      if (idx < 0) return
      this.items.splice(idx, 1)
      if (this.activeId === id) {
        const next = this.items[idx] || this.items[idx - 1] || this.items[0]
        this.activeId = next ? next.id : ''
      }
      if (this.items.length === 0) this.ensureHome()
      this.persist()
    },
    closeOthers(id: string) {
      this.items = this.items.filter((s) => s.id === id)
      this.activeId = id
    },
    closeAll() {
      this.items = []
      this.ensureHome()
      this.persist()
    },
    cycle(dir: number) {
      if (this.items.length < 2) return
      const idx = this.activeIndex
      const next = (idx + dir + this.items.length) % this.items.length
      this.activeId = this.items[next].id
    }
  }
})
