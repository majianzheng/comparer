<script setup lang="ts">
import { ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import {
  remoteFetch,
  remoteFetchTree,
  remoteList,
  type RemoteRequest,
  type RemoteFile,
  type RemoteTreeResult,
  type RemoteEntry,
  type RemoteScheme,
  type RemoteAuth
} from '@/api'

/**
 * 远程端点选择器。
 * - 默认双栏：工具菜单里的「远程文件比较」，两侧远程或远程-远程。
 * - single + folder：路径输入框里的远程文件/文件夹选择，只选一侧，交给调用方取回。
 */
const props = withDefaults(
  defineProps<{
    single?: boolean
    folder?: boolean
    title?: string
  }>(),
  { single: false, folder: false, title: '' }
)

const visible = defineModel<boolean>({ default: false })
const emit = defineEmits<{
  (e: 'compare', paths: string[]): void
  (e: 'select', req: RemoteRequest): void
}>()
const { t } = useI18n()

const DEFAULT_PORT: Record<RemoteScheme, number> = {
  sftp: 22,
  scp: 22,
  ftp: 21,
  ftps: 990,
  https: 443,
  http: 80
}

function blank(scheme: RemoteScheme = 'sftp'): RemoteRequest {
  return {
    scheme,
    host: '',
    port: DEFAULT_PORT[scheme],
    path: '',
    auth: 'password',
    user: '',
    password: '',
    key: '',
    passphrase: '',
    cert: '',
    certKey: '',
    token: '',
    explicitTls: false
  }
}

const left = ref<RemoteRequest>(blank())
const right = ref<RemoteRequest>(blank())
const busy = ref(false)
const error = ref('')
const entries = ref<RemoteEntry[]>([])

const isSsh = (s: RemoteScheme) => s === 'sftp' || s === 'scp'
const isHttp = (s: RemoteScheme) => s === 'http' || s === 'https'
const canBrowse = (s: RemoteRequest) => ['ftp', 'ftps', 'sftp'].includes(s.scheme)

function authOptions(s: RemoteRequest): { value: RemoteAuth; label: string }[] {
  if (isSsh(s.scheme)) {
    return [
      { value: 'password', label: t('remote.authPassword') },
      { value: 'key', label: t('remote.authKey') },
      { value: 'agent', label: t('remote.authAgent') }
    ]
  }
  if (isHttp(s.scheme)) {
    return [
      { value: 'anonymous', label: t('remote.authAnonymous') },
      { value: 'password', label: t('remote.authPassword') },
      { value: 'bearer', label: t('remote.authBearer') },
      { value: 'cert', label: t('remote.authCert') }
    ]
  }
  return [
    { value: 'anonymous', label: t('remote.authAnonymous') },
    { value: 'password', label: t('remote.authPassword') },
    { value: 'cert', label: t('remote.authCert') }
  ]
}

watch(
  () => left.value.scheme,
  () => {
    if (!authOptions(left.value).some((o) => o.value === left.value.auth)) {
      left.value.auth = authOptions(left.value)[0].value
    }
    entries.value = []
  }
)
watch(
  () => right.value.scheme,
  () => {
    if (!authOptions(right.value).some((o) => o.value === right.value.auth)) {
      right.value.auth = authOptions(right.value)[0].value
    }
  }
)

function setScheme(side: RemoteRequest, scheme: RemoteScheme) {
  side.scheme = scheme
  side.port = DEFAULT_PORT[scheme]
  if (!authOptions(side).some((o) => o.value === side.auth)) side.auth = authOptions(side)[0].value
  entries.value = []
}

function valid(s: RemoteRequest): boolean {
  return !!s.host.trim() && !!s.path.trim()
}

/** 目录列表：远端文件选择器里可以逐级进入目录。 */
async function browse(s: RemoteRequest) {
  error.value = ''
  if (!valid(s)) {
    error.value = t('remote.needFull')
    return
  }
  if (!canBrowse(s)) {
    error.value = t('remote.listUnsupported')
    return
  }
  busy.value = true
  try {
    entries.value = await remoteList({ ...s })
  } catch (e: any) {
    error.value = String(e?.message ?? e)
  } finally {
    busy.value = false
  }
}

function enter(entry: RemoteEntry) {
  if (entry.isDir) {
    left.value.path = entry.path
    void browse(left.value)
  } else {
    left.value.path = entry.path
  }
}

function parent() {
  const p = left.value.path.replace(/\/+$/, '')
  const idx = p.lastIndexOf('/')
  left.value.path = idx > 0 ? p.slice(0, idx) : '/'
  void browse(left.value)
}

async function selectOne() {
  if (!valid(left.value)) {
    error.value = t('remote.needFull')
    return
  }
  emit('select', { ...left.value })
  visible.value = false
}

async function run() {
  const sides = props.single ? [left.value] : [left.value, right.value]
  if (sides.some((s) => !valid(s))) {
    error.value = t('remote.needFull')
    return
  }
  busy.value = true
  error.value = ''
  try {
    if (props.single) {
      emit('select', { ...left.value })
    } else {
      const paths: string[] = []
      for (const s of sides) {
        if (props.folder) {
          const tree: RemoteTreeResult = await remoteFetchTree({ ...s })
          paths.push(tree.path)
        } else {
          const file: RemoteFile = await remoteFetch({ ...s })
          paths.push(file.path)
        }
      }
      emit('compare', paths)
    }
    visible.value = false
  } catch (e: any) {
    error.value = String(e?.message ?? e)
  } finally {
    busy.value = false
  }
}

const schemes: RemoteScheme[] = ['sftp', 'scp', 'ftp', 'ftps', 'https', 'http']
</script>

<template>
  <el-dialog
    v-model="visible"
    :title="props.title || (props.folder ? t('remote.folderTitle') : t('menu.remote'))"
    width="780px"
    align-center
  >
    <div class="remote-body">
      <div v-for="(side, idx) in props.single ? [left] : [left, right]" :key="idx" class="remote-side">
        <div class="side-head">
          <strong>{{ props.single ? (props.folder ? t('remote.folderTitle') : t('remote.fileTitle')) : (idx === 0 ? t('home.left') : t('home.right')) }}</strong>
          <el-select
            :model-value="side.scheme"
            size="small"
            class="scheme"
            @update:model-value="setScheme(side, $event as RemoteScheme)"
          >
            <el-option v-for="s in schemes" :key="s" :value="s" :label="s.toUpperCase()" />
          </el-select>
        </div>

        <div class="row">
          <el-input v-model="side.host" size="small" :placeholder="t('remote.host')" />
          <el-input-number v-model="side.port" size="small" :min="1" :max="65535" :controls="false" class="port" />
        </div>
        <div class="row">
          <el-input v-model="side.path" size="small" :placeholder="t('remote.path')" spellcheck="false" />
          <el-button v-if="props.single && canBrowse(side)" size="small" :loading="busy" @click="browse(side)">
            {{ t('remote.browse') }}
          </el-button>
        </div>

        <div v-if="props.single && entries.length" class="remote-list">
          <button class="up" @click="parent">..</button>
          <button v-for="e in entries" :key="e.path" @click="enter(e)">
            <span class="e-ico">{{ e.isDir ? '📁' : '📄' }}</span>
            <span class="e-name">{{ e.name }}</span>
            <span class="e-size">{{ e.isDir ? '' : e.size }}</span>
          </button>
        </div>

        <el-radio-group v-model="side.auth" size="small" class="auth">
          <el-radio-button v-for="a in authOptions(side)" :key="a.value" :value="a.value">
            {{ a.label }}
          </el-radio-button>
        </el-radio-group>

        <template v-if="side.auth === 'password'">
          <div class="row">
            <el-input v-model="side.user" size="small" :placeholder="t('remote.user')" autocomplete="username" />
            <el-input v-model="side.password" size="small" type="password" show-password :placeholder="t('remote.password')" autocomplete="current-password" />
          </div>
        </template>
        <template v-else-if="side.auth === 'key'">
          <el-input v-model="side.user" size="small" :placeholder="t('remote.userOptional')" />
          <el-input v-model="side.key" size="small" :placeholder="t('remote.key')" spellcheck="false" />
          <el-input v-model="side.passphrase" size="small" type="password" show-password :placeholder="t('remote.passphrase')" />
        </template>
        <template v-else-if="side.auth === 'agent'">
          <el-input v-model="side.user" size="small" :placeholder="t('remote.userOptional')" />
        </template>
        <template v-else-if="side.auth === 'cert'">
          <el-input v-model="side.cert" size="small" :placeholder="t('remote.cert')" spellcheck="false" />
          <el-input v-model="side.certKey" size="small" :placeholder="t('remote.certKey')" spellcheck="false" />
          <el-input v-model="side.password" size="small" type="password" show-password :placeholder="t('remote.certPass')" />
        </template>
        <template v-else-if="side.auth === 'bearer'">
          <el-input v-model="side.token" size="small" type="password" show-password :placeholder="t('remote.token')" />
        </template>
        <div v-else class="auth-note">{{ t('remote.anonymousNote') }}</div>

        <el-checkbox v-if="side.scheme === 'ftp'" v-model="side.explicitTls" size="small">
          {{ t('remote.explicitTls') }}
        </el-checkbox>
      </div>
    </div>
    <div v-if="error" class="remote-error">{{ error }}</div>
    <div class="remote-hint">{{ t('remote.hint') }}</div>

    <template #footer>
      <el-button size="small" @click="visible = false">{{ t('common.cancel') }}</el-button>
      <el-button size="small" type="primary" :loading="busy" @click="run">
        {{ props.single ? t('remote.select') : t('remote.compare') }}
      </el-button>
    </template>
  </el-dialog>
</template>

<style scoped>
.remote-body {
  display: flex;
  gap: 18px;
}
.remote-side {
  flex: 1 1 0;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 9px;
  padding: 12px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-subtle);
}
.side-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  font-size: 12px;
  color: var(--text-2);
}
.scheme { width: 104px; }
.row { display: flex; gap: 8px; }
.port { width: 84px; flex: 0 0 auto; }
.auth { align-self: flex-start; }
.auth-note { font-size: 11px; color: var(--text-3); min-height: 18px; }
.remote-list {
  max-height: 150px;
  overflow-y: auto;
  border: 1px solid var(--border);
  border-radius: 4px;
  background: var(--bg);
}
.remote-list button {
  display: flex;
  gap: 8px;
  width: 100%;
  border: 0;
  background: transparent;
  color: var(--text-1);
  font-size: 11px;
  padding: 5px 8px;
  text-align: left;
  cursor: pointer;
}
.remote-list button:hover { background: var(--bg-hover); }
.remote-list .e-name { flex: 1; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.remote-list .e-size { color: var(--text-3); }
.remote-error { margin-top: 10px; font-size: 12px; color: #c0392b; word-break: break-all; }
.remote-hint { margin-top: 8px; font-size: 11px; color: var(--text-3); line-height: 1.5; }
</style>
