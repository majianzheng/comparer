<script setup lang="ts">
import { useI18n } from 'vue-i18n'
import { useSessions, type SessionKind } from '@/stores/sessions'
import { useHistory } from '@/stores/history'
import { shortPath } from '@/api'

const { t } = useI18n()
const sessions = useSessions()
const history = useHistory()

const emit = defineEmits<{ (e: 'open-history', item: any): void }>()

defineProps<{ session?: unknown }>()

const cards: { kind: Exclude<SessionKind, 'home'>; icon: string; tint: string }[] = [
  { kind: 'text', icon: 'Document', tint: 'linear-gradient(135deg,#3d8bfd,#2f6fe0)' },
  { kind: 'folder', icon: 'Folder', tint: 'linear-gradient(135deg,#f0a33c,#e0851f)' },
  { kind: 'hex', icon: 'Grid', tint: 'linear-gradient(135deg,#6d7bf7,#5462e0)' },
  { kind: 'image', icon: 'Picture', tint: 'linear-gradient(135deg,#38bfa6,#20a08b)' },
  { kind: 'table', icon: 'Tickets', tint: 'linear-gradient(135deg,#e2689a,#cf4a80)' },
  { kind: 'merge', icon: 'Share', tint: 'linear-gradient(135deg,#9a6ef0,#7f52dd)' },
  { kind: 'multi', icon: 'Files', tint: 'linear-gradient(135deg,#4b9be0,#2f7fc4)' }
]

function open(kind: Exclude<SessionKind, 'home'>) {
  sessions.add(kind)
}

function resume(r: any) {
  emit('open-history', r)
}

const KIND_LABEL: Record<string, string> = {
  text: 'home.text',
  doc: 'home.text',
  folder: 'home.folder',
  hex: 'home.hex',
  image: 'home.image',
  table: 'home.table',
  merge: 'home.merge',
  multi: 'home.multi'
}

function kindLabel(kind: string) {
  return t(KIND_LABEL[kind] ?? 'home.text')
}

function when(ts: number) {
  const d = new Date(ts)
  const today = new Date()
  const same = d.toDateString() === today.toDateString()
  const p = (x: number) => String(x).padStart(2, '0')
  return same ? `${p(d.getHours())}:${p(d.getMinutes())}` : `${d.getMonth() + 1}/${d.getDate()}`
}

function baseName(p: string) {
  const parts = p.replace(/[\\/]+$/, '').split(/[\\/]/)
  return parts[parts.length - 1] || p
}
</script>

<template>
  <div class="home">
    <div class="home-inner">
      <div class="hero">
        <img src="@/assets/logo.png" class="hero-logo" alt="Comparer" />
        <div>
          <h1>{{ t('home.title') }}</h1>
          <p>{{ t('home.subtitle') }}</p>
        </div>
      </div>

      <div class="cards">
        <button v-for="c in cards" :key="c.kind" class="card" @click="open(c.kind)">
          <span class="card-ico" :style="{ background: c.tint }">
            <el-icon :size="17"><component :is="c.icon" /></el-icon>
          </span>
          <span class="card-title">{{ t(`home.${c.kind}`) }}</span>
          <span class="card-desc">{{ t(`home.${c.kind}Desc`) }}</span>
          <span class="card-arrow"><el-icon :size="13"><ArrowRight /></el-icon></span>
        </button>
      </div>

      <div class="recent" v-if="history.items.length">
        <div class="recent-head">
          <span>{{ t('home.history') }}</span>
          <button class="link-btn" @click="history.clear()">{{ t('home.clearHistory') }}</button>
        </div>
        <div class="recent-list">
          <div v-for="r in history.items.slice(0, 10)" :key="r.id" class="recent-item" @click="resume(r)">
            <el-icon :size="13" class="ri-ico"><Clock /></el-icon>
            <span class="ri-kind">{{ kindLabel(r.kind) }}</span>
            <span class="ri-path" :title="r.left">{{ shortPath(r.left, 58) }}</span>
            <span class="ri-pair" v-if="r.right" :title="r.right">↔ {{ shortPath(r.right, 40) }}</span>
            <span class="ri-count" v-if="r.count > 1">{{ t('home.historyCount', { n: r.count }) }}</span>
            <span class="ri-time">{{ when(r.at) }}</span>
            <button class="ri-del" :title="t('common.remove')" @click.stop="history.remove(r.id)">
              <el-icon :size="11"><Close /></el-icon>
            </button>
          </div>
        </div>
        <div class="recent-hint">{{ t('home.historyHint') }}</div>
      </div>
    </div>

    <div class="home-foot">{{ t('home.tip') }}</div>
  </div>
</template>

<style scoped>
.home {
  flex: 1 1 auto;
  min-height: 0;
  overflow-y: auto;
  padding: 30px 34px 18px;
  display: flex;
  flex-direction: column;
  gap: 22px;
}

.home-inner {
  margin: auto 0;
  display: flex;
  flex-direction: column;
  gap: 22px;
  width: 100%;
}

.hero {
  display: flex;
  align-items: center;
  gap: 14px;
}
.hero-logo {
  width: 46px;
  height: 46px;
  border-radius: 12px;
  box-shadow: 0 4px 14px rgba(47, 111, 224, 0.22);
}
.hero h1 {
  margin: 0;
  font-size: 20px;
  font-weight: 700;
  letter-spacing: -0.2px;
  color: var(--text-1);
}
.hero p {
  margin: 3px 0 0;
  font-size: 12.5px;
  color: var(--text-3);
}

.cards {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(232px, 1fr));
  gap: 12px;
  max-width: 1080px;
}

.card {
  position: relative;
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  gap: 5px;
  padding: 15px 15px 16px;
  border: 1px solid var(--border);
  background: var(--bg-surface);
  border-radius: 11px;
  text-align: left;
  transition: border-color var(--dur), box-shadow var(--dur), transform var(--dur);
  overflow: hidden;
}
.card:hover {
  border-color: var(--accent);
  box-shadow: 0 6px 20px rgba(47, 111, 224, 0.13);
  transform: translateY(-1px);
}
.card-ico {
  width: 31px;
  height: 31px;
  border-radius: 9px;
  display: grid;
  place-items: center;
  color: #fff;
  margin-bottom: 4px;
}
.card-title {
  font-size: 13.5px;
  font-weight: 640;
  color: var(--text-1);
}
.card-desc {
  font-size: 11.5px;
  line-height: 1.5;
  color: var(--text-3);
}
.card-arrow {
  position: absolute;
  right: 14px;
  top: 16px;
  color: var(--text-3);
  opacity: 0;
  transition: opacity var(--dur), transform var(--dur);
}
.card:hover .card-arrow {
  opacity: 1;
  transform: translateX(2px);
  color: var(--accent);
}

.recent {
  max-width: 1080px;
}
.recent-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  font-size: 11px;
  font-weight: 700;
  letter-spacing: 0.6px;
  text-transform: uppercase;
  color: var(--text-3);
  margin-bottom: 7px;
}
.recent-list {
  display: flex;
  flex-direction: column;
  border: 1px solid var(--border);
  border-radius: 10px;
  overflow: hidden;
}
.link-btn {
  border: 0;
  background: transparent;
  color: var(--text-3);
  font-size: 11px;
  cursor: pointer;
  padding: 0 2px;
}
.link-btn:hover {
  color: var(--accent);
}
.recent-item {
  cursor: pointer;
  display: flex;
  align-items: center;
  gap: 9px;
  padding: 8px 12px;
  border: 0;
  background: var(--bg-surface);
  border-bottom: 1px solid var(--border);
  text-align: left;
  font-size: 12px;
  color: var(--text-2);
}
.recent-item:last-child {
  border-bottom: 0;
}
.recent-item:hover {
  background: var(--bg-hover);
}
.ri-ico {
  color: var(--text-3);
}
.ri-count {
  font-size: 10.5px;
  color: var(--text-3);
  flex: 0 0 auto;
}
.ri-del {
  display: inline-grid;
  place-items: center;
  width: 18px;
  height: 18px;
  border: 0;
  border-radius: 4px;
  background: transparent;
  color: var(--text-3);
  cursor: pointer;
  opacity: 0;
  flex: 0 0 auto;
}
.recent-item:hover .ri-del {
  opacity: 1;
}
.ri-del:hover {
  background: var(--diff-del-inline, rgba(220, 80, 80, 0.16));
  color: #c0392b;
}
.recent-hint {
  margin-top: 6px;
  font-size: 11px;
  color: var(--text-3);
}
.ri-kind {
  color: var(--accent);
  font-size: 11px;
  background: var(--accent-soft);
  padding: 1px 7px;
  border-radius: 5px;
  flex: 0 0 auto;
}
.ri-path {
  font-family: var(--font-mono);
  font-size: 11.5px;
  color: var(--text-1);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.ri-pair {
  font-family: var(--font-mono);
  font-size: 11.5px;
  color: var(--text-3);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.ri-time {
  margin-left: auto;
  font-size: 11px;
  color: var(--text-3);
  flex: 0 0 auto;
}

.home-foot {
  margin-top: auto;
  font-size: 11px;
  color: var(--text-3);
  text-align: center;
  padding-top: 6px;
}
</style>
