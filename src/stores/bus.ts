import { defineStore } from 'pinia'

/**
 * 极简命令总线：菜单栏/快捷键发出的「针对当前视图」的命令（刷新、交换、切换高亮…）
 * 由活动视图自己 watch 处理，避免 App 逐个视图写 ref。
 */
export const useBus = defineStore('bus', {
  state: () => ({
    cmd: '' as string,
    seq: 0
  }),
  actions: {
    emit(cmd: string) {
      this.cmd = cmd
      this.seq++
    }
  }
})
