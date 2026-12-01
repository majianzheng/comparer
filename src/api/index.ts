import { invoke, convertFileSrc } from '@tauri-apps/api/core'
import { open as openDialog, save as saveDialog } from '@tauri-apps/plugin-dialog'

/* ---------------- text ---------------- */

export interface Span {
  s: number
  e: number
}
export interface LoadedText {
  path: string
  name: string
  encoding: string
  eol: string
  /** 每一行的行尾类型：CRLF / LF / CR / 空 */
  eols: string[]
  size: number
  binary: boolean
  trailingNewline: boolean
  /** 最长一行的显示列数（CJK 记 2） */
  maxCols: number
  lines: string[]
}
export type RowKind = 'equal' | 'delete' | 'insert' | 'replace'
export interface DiffRow {
  /** 该差异行在完整行序列中的下标（等值行不传输，前端按序号补齐） */
  idx: number
  l: number | null
  r: number | null
  k: RowKind
  /** 空数组不会出现在 JSON 里（后端省略了） */
  ls?: Span[]
  rs?: Span[]
  /** 两侧差异只是空白字符 */
  wsOnly?: boolean
}
export interface TextCompareResult {
  left: LoadedText
  right: LoadedText
  /** 行总数（含等值行） */
  total: number
  /** 只含差异行 */
  diffs: DiffRow[]
  stats: { equal: number; modified: number; inserted: number; deleted: number }
}

export interface TextOptions {
  ignoreWhitespace: boolean
  ignoreCase: boolean
}

export const compareText = (left: string, right: string, options: TextOptions) =>
  invoke<TextCompareResult>('compare_text', { left, right, options })

export interface SyncResult {
  target: string
  applied: number
  bytes: number
  backup: string | null
  /** 若目标侧是远程取回的临时文件，回写后这里给出远端路径 */
  remote?: string | null
}

/** Replace one diff block on `target` with the other side's content and write it back. */
export const syncTextBlock = (
  left: string,
  right: string,
  target: 'left' | 'right',
  row: number,
  options: TextOptions,
  single = false
) => invoke<SyncResult>('sync_text_block', { req: { left, right, target, row, single, options } })

/** 只重算差异行：前端已持有两侧文本时用，省掉整份文件的重传。 */
export const recompare = (
  left: string,
  right: string,
  kind: 'text' | 'doc',
  options: TextOptions
) =>
  invoke<{ total: number; diffs: DiffRow[]; stats: TextCompareResult['stats'] }>('recompare', {
    left,
    right,
    kind,
    options
  })

export const previewText = (path: string, maxLines = 400) =>
  invoke<LoadedText>('preview_text', { path, maxLines })

/* ---------------- folder ---------------- */

export type FolderStatus =
  | 'same'
  | 'differ'
  | 'leftOnly'
  | 'rightOnly'
  | 'newerLeft'
  | 'newerRight'
  | 'conflict'

export interface SideMeta {
  size: number
  mtime: number
  isDir: boolean
}
export interface FolderEntry {
  rel: string
  name: string
  depth: number
  isDir: boolean
  status: FolderStatus
  left: SideMeta | null
  right: SideMeta | null
}
export interface FolderCompareResult {
  leftRoot: string
  rightRoot: string
  entries: FolderEntry[]
  stats: {
    total: number
    same: number
    differ: number
    leftOnly: number
    rightOnly: number
    conflict: number
    leftSize: number
    rightSize: number
    leftFiles: number
    rightFiles: number
  }
  elapsedMs: number
}

export interface FolderOptions {
  recursive: boolean
  compareMode: 'sizeTime' | 'size' | 'content'
  filters: string[]
  showHidden: boolean
  ignoreCaseNames: boolean
}

export const compareFolders = (left: string, right: string, options: FolderOptions) =>
  invoke<FolderCompareResult>('compare_folders', { left, right, options })

/* ---------------- hex ---------------- */

export interface HexPage {
  offset: number
  left: number[]
  right: number[]
  leftSize: number
  rightSize: number
}
export interface HexStats {
  leftSize: number
  rightSize: number
  differingBytes: number
  firstDiff: number | null
}

export const hexRead = (left: string, right: string, offset: number, len: number) =>
  invoke<HexPage>('hex_read', { req: { left, right, offset, len } })

export const hexStats = (left: string, right: string) => invoke<HexStats>('hex_stats', { left, right })

export const hexSeek = (left: string, right: string, from: number, dir: number) =>
  invoke<number | null>('hex_seek', { left, right, from, dir })

/* ---------------- table ---------------- */

export interface TableRowRef {
  l: number | null
  r: number | null
  k: 'equal' | 'replace' | 'insert' | 'delete'
  cells: number[]
}
export interface TableResult {
  leftRows: string[][]
  rightRows: string[][]
  rows: TableRowRef[]
  leftDelimiter: string
  rightDelimiter: string
  leftEncoding: string
  rightEncoding: string
  /** 工作簿的全部工作表名（CSV 为空数组） */
  leftSheets: string[]
  rightSheets: string[]
  /** 实际比较的工作表 */
  leftSheet: string
  rightSheet: string
  cols: number
  equal: number
  modified: number
  inserted: number
  deleted: number
}

export interface TableOptions {
  delimiter?: string
  leftSheet?: string | null
  rightSheet?: string | null
}

export const compareTables = (left: string, right: string, options: TableOptions = {}) =>
  invoke<TableResult>('compare_tables', {
    left,
    right,
    options: {
      delimiter: options.delimiter ?? 'auto',
      leftSheet: options.leftSheet ?? null,
      rightSheet: options.rightSheet ?? null
    }
  })

/* ---------------- merge ---------------- */

export interface MergeRow {
  l: string | null
  c: string | null
  r: string | null
  ln: number | null
  cn: number | null
  rn: number | null
  k: 'equal' | 'leftChanged' | 'rightChanged' | 'bothSame' | 'conflict' | 'leftOnly' | 'rightOnly'
}
export interface MergeResult {
  rows: MergeRow[]
  conflicts: number
  leftChanges: number
  rightChanges: number
  centerPath: string
  centerEncoding: string
  centerEol: string
}

export const compareMerge = (left: string, center: string, right: string, ignoreWhitespace = false, ignoreCase = false) =>
  invoke<MergeResult>('compare_merge', { req: { left, center, right, ignoreWhitespace, ignoreCase } })

/* ---------------- fs ---------------- */

export interface CopyReport {
  files: number
  dirs: number
  bytes: number
  /** 若目标是远程取回的临时文件/目录，复制后回写远端路径 */
  remote?: string | null
}

export const copyPath = (from: string, to: string) =>
  invoke<CopyReport>('copy_path', { from, to })

/** 删除本地路径；若对应远端取回文件，同步删除并返回远端路径 */
export const deletePath = (path: string) => invoke<string | null>('delete_path', { path })

export const writeTextFile = (path: string, content: string) =>
  invoke<number>('write_text_file', { path, content })

export interface SaveResult {
  path: string
  bytes: number
  backup: string | null
  encoding: string
  eol: string
  /** 若保存的是远程取回的临时文件，回写后这里给出远端路径 */
  remote?: string | null
}

/** 把编辑后的整份行写回文件（沿用原编码/行尾，先备份 .comparer.bak）。 */
export const saveTextLines = (path: string, lines: string[]) =>
  invoke<SaveResult>('save_text_lines', { req: { path, lines } })

export const pathExists = (path: string) => invoke<boolean>('path_exists', { path })

export const pathsExist = (paths: string[]) => invoke<boolean[]>('paths_exist', { paths })

/* ---------------- detect / multi / documents ---------------- */

export type PathKind = 'folder' | 'image' | 'pdf' | 'office' | 'table' | 'hex' | 'text'

export interface PathInfo {
  path: string
  name: string
  size: number
  mtime: number
  isDir: boolean
  kind: PathKind
  detail: string
}

export const detectPaths = (paths: string[]) => invoke<PathInfo[]>('detect_paths', { paths })

export const detectPair = (left: string, right: string) => invoke<string>('detect_pair', { left, right })

export const compareDocuments = (left: string, right: string, options: TextOptions) =>
  invoke<TextCompareResult>('compare_documents', { left, right, options })

export interface MultiEntry extends PathInfo {
  sameAsBase: boolean
}

export const quickCompare = (paths: string[]) => invoke<MultiEntry[]>('quick_compare', { paths })

/* ---------------- shell integration ---------------- */

export interface ShellMenuStatus {
  registered: boolean
  currentExe: string
  registeredExe: string | null
}

export const shellMenuStatus = () => invoke<ShellMenuStatus>('shell_menu_status')
export const shellMenuSet = (enable: boolean) => invoke<boolean>('shell_menu_set', { enable })
export const takeCliPaths = () => invoke<string[]>('take_cli_paths')

export const appMeta = () =>
  invoke<{ version: string; platform: string; arch: string; tauri: string }>('app_meta')

/* ---------------- dialogs / helpers ---------------- */

export async function pickFile(title?: string, defaultPath?: string): Promise<string | null> {
  const res = await openDialog({
    title,
    multiple: false,
    directory: false,
    defaultPath: defaultPath || undefined
  })
  if (Array.isArray(res)) return res[0] ?? null
  return (res as string | null) ?? null
}

export async function pickFolder(title?: string, defaultPath?: string): Promise<string | null> {
  const res = await openDialog({
    title,
    multiple: false,
    directory: true,
    defaultPath: defaultPath || undefined
  })
  if (Array.isArray(res)) return res[0] ?? null
  return (res as string | null) ?? null
}

/** 一次选多个文件（多文件比较用）。 */
export async function pickFiles(title?: string, defaultPath?: string): Promise<string[]> {
  const res = await openDialog({
    title,
    multiple: true,
    directory: false,
    defaultPath: defaultPath || undefined
  })
  if (Array.isArray(res)) return res as string[]
  return res ? [res as string] : []
}

export async function pickSavePath(title?: string, defaultPath?: string): Promise<string | null> {
  const res = await saveDialog({ title, defaultPath })
  return (res as string | null) ?? null
}

/* ---------------- image ---------------- */

export interface ImageDiffResult {
  path: string
  changed: number
  width: number
  height: number
  leftWidth: number
  leftHeight: number
  rightWidth: number
  rightHeight: number
  sameSize: boolean
}

/** 像素差值图：在 Rust 里算，避免 WebView 画布被 asset 协议污染。 */
export const imageDiff = (left: string, right: string) =>
  invoke<ImageDiffResult>('image_diff', { left, right })

export const toAssetUrl = (path: string) => convertFileSrc(path)

export function formatBytes(n?: number | null): string {
  if (n === undefined || n === null) return ''
  if (n < 1024) return `${n} B`
  const units = ['KB', 'MB', 'GB', 'TB']
  let v = n / 1024
  let i = 0
  while (v >= 1024 && i < units.length - 1) {
    v /= 1024
    i++
  }
  return `${v < 10 ? v.toFixed(2) : v.toFixed(1)} ${units[i]}`
}

export function formatTime(ms?: number | null): string {
  if (!ms) return ''
  const d = new Date(ms)
  const p = (x: number) => String(x).padStart(2, '0')
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())} ${p(d.getHours())}:${p(d.getMinutes())}:${p(d.getSeconds())}`
}

export function joinPath(root: string, rel: string): string {
  const sep = root.includes('\\') ? '\\' : '/'
  const clean = rel.replace(/^[\\/]+/, '').replace(/\//g, sep)
  const base = root.replace(/[\\/]+$/, '')
  return `${base}${sep}${clean}`
}

export function shortPath(p?: string, max = 46): string {
  if (!p) return ''
  if (p.length <= max) return p
  const head = p.slice(0, 12)
  const tail = p.slice(-(max - 15))
  return `${head}…${tail}`
}

/* ---------------- remote (FTP / SFTP) ---------------- */

export type RemoteScheme = 'sftp' | 'scp' | 'ftp' | 'ftps' | 'https' | 'http'
export type RemoteAuth = 'password' | 'key' | 'agent' | 'anonymous' | 'cert' | 'bearer'

export interface RemoteRequest {
  scheme: RemoteScheme
  host: string
  port: number
  path: string
  auth: RemoteAuth
  user: string
  password: string
  /** SSH 私钥文件 */
  key: string
  /** 私钥口令短语 */
  passphrase: string
  /** TLS 客户端证书 */
  cert: string
  /** 客户端证书私钥（单独存放时） */
  certKey: string
  /** Bearer Token */
  token: string
  /** FTP 显式 TLS（ftp:// + STARTTLS） */
  explicitTls: boolean
}

export interface RemoteFile {
  path: string
  name: string
  size: number
}

export interface RemoteEntry {
  name: string
  path: string
  isDir: boolean
  size: number
}

export interface RemoteTreeResult {
  path: string
  name: string
  size: number
  fileCount: number
}

/** 取回远端文件到临时目录；凭据走 stdin，不进命令行 */
export const remoteFetch = (req: RemoteRequest) => invoke<RemoteFile>('remote_fetch', { req })

/** 列出远端目录（FTP / FTPS / SFTP） */
export const remoteList = (req: RemoteRequest) => invoke<RemoteEntry[]>('remote_list', { req })

/** 递归取回远端目录，返回本地临时目录 */
export const remoteFetchTree = (req: RemoteRequest) => invoke<RemoteTreeResult>('remote_fetch_tree', { req })

/** 查询本地路径是否对应一次远程取回（用于 REMOTE 标记与回写判断） */
export const isRemotePath = (path: string) => invoke<boolean>('is_remote_path', { path })
