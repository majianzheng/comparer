import { defineStore } from 'pinia'

export interface StatusInfo {
  left?: string
  right?: string
  info?: string
  extra?: string
}

/** Per-session status bar text, so inactive tabs never overwrite the active one. */
export const useStatus = defineStore('status', {
  state: () => ({
    map: {} as Record<string, StatusInfo>
  }),
  getters: {
    for: (state) => (id: string): StatusInfo => state.map[id] || {}
  },
  actions: {
    set(id: string, info: StatusInfo) {
      this.map[id] = info
    }
  }
})
