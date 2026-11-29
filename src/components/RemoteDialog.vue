<script setup lang="ts">
import { ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { remoteFetch, type RemoteRequest, type RemoteFile, type RemoteScheme, type RemoteAuth } from '@/api'

/** 工具 → 远程比较：取回两侧文件后交给已有的比较视图。 */
const visible = defineModel<boolean>({ default: false })
const emit = defineEmits<{ (e: 'compare', paths: string[]): void }>()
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

const isSsh = (s: RemoteScheme) => s === 'sftp' || s === 'scp'
const isHttp = (s: RemoteScheme) => s === 'http' || s === 'https'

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

// 切协议时把不适用的认证方式纠到默认值，避免无效组合
watch(
  () => left.value.scheme,
  (s) => {
    if (!authOptions(left.value).some((o) => o.value === left.value.auth)) {
      left.value.auth = authOptions(left.value)[0].value
    }
    void s
  }
)
watch(
  () => right.value.scheme,
  (s) => {
    if (!authOptions(right.value).some((o) => o.value === right.value.auth)) {
      right.value.auth = authOptions(right.value)[0].value
    }
    void s
  }
)

function setScheme(side: RemoteRequest, scheme: RemoteScheme) {
  side.scheme = scheme
  side.port = DEFAULT_PORT[scheme]
  if (!authOptions(side).some((o) => o.value === side.auth)) side.auth = authOptions(side)[0].value
}

async function run() {
  const sides = [left.value, right.value]
  if (sides.some((s) => !s.host.trim() || !s.path.trim())) {
    error.value = t('remote.needFull')
    return
  }
  busy.value = true
  error.value = ''
  try {
    const files: RemoteFile[] = []
    for (const s of sides) files.push(await remoteFetch({ ...s }))
    emit('compare', files.map((f) => f.path))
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
  <el-dialog v-model="visible" :title="t('menu.remote')" width="780px" align-center>
    <div class="remote-body">
      <div v-for="(side, idx) in [left, right]" :key="idx" class="remote-side">
        <div class="side-head">
          <strong>{{ idx === 0 ? t('home.left') : t('home.right') }}</strong>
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
          <el-input-number
            v-model="side.port"
            size="small"
            :min="1"
            :max="65535"
            :controls="false"
            class="port"
          />
        </div>
        <el-input v-model="side.path" size="small" :placeholder="t('remote.path')" spellcheck="false" />

        <el-radio-group v-model="side.auth" size="small" class="auth">
          <el-radio-button v-for="a in authOptions(side)" :key="a.value" :value="a.value">
            {{ a.label }}
          </el-radio-button>
        </el-radio-group>

        <template v-if="side.auth === 'password'">
          <div class="row">
            <el-input v-model="side.user" size="small" :placeholder="t('remote.user')" autocomplete="username" />
            <el-input
              v-model="side.password"
              size="small"
              type="password"
              show-password
              :placeholder="t('remote.password')"
              autocomplete="current-password"
            />
          </div>
        </template>

        <template v-else-if="side.auth === 'key'">
          <el-input v-model="side.user" size="small" :placeholder="t('remote.userOptional')" />
          <el-input v-model="side.key" size="small" :placeholder="t('remote.key')" spellcheck="false" />
          <el-input
            v-model="side.passphrase"
            size="small"
            type="password"
            show-password
            :placeholder="t('remote.passphrase')"
          />
        </template>

        <template v-else-if="side.auth === 'agent'">
          <el-input v-model="side.user" size="small" :placeholder="t('remote.userOptional')" />
        </template>

        <template v-else-if="side.auth === 'cert'">
          <el-input v-model="side.cert" size="small" :placeholder="t('remote.cert')" spellcheck="false" />
          <el-input v-model="side.certKey" size="small" :placeholder="t('remote.certKey')" spellcheck="false" />
          <el-input
            v-model="side.password"
            size="small"
            type="password"
            show-password
            :placeholder="t('remote.certPass')"
          />
        </template>

        <template v-else-if="side.auth === 'bearer'">
          <el-input
            v-model="side.token"
            size="small"
            type="password"
            show-password
            :placeholder="t('remote.token')"
          />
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
      <el-button size="small" type="primary" :loading="busy" @click="run">{{ t('remote.compare') }}</el-button>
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
.scheme {
  width: 104px;
}
.row {
  display: flex;
  gap: 8px;
}
.port {
  width: 84px;
  flex: 0 0 auto;
}
.auth {
  align-self: flex-start;
}
.auth-note {
  font-size: 11px;
  color: var(--text-3);
  min-height: 18px;
}
.remote-error {
  margin-top: 10px;
  font-size: 12px;
  color: #c0392b;
  word-break: break-all;
}
.remote-hint {
  margin-top: 8px;
  font-size: 11px;
  color: var(--text-3);
  line-height: 1.5;
}
</style>
