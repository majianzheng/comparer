/**
 * Dev-only shim: lets the UI run in a plain browser (`vite`) without Tauri.
 * It is loaded lazily and only when `__TAURI_INTERNALS__` is missing, so the
 * production bundle never touches it.
 */

const ROOT = 'D:/apps/comparer/samples'

const TEXT_LEFT = [
  '// Comparer sample — left side',
  'use std::collections::HashMap;',
  '',
  'fn main() {',
  '    let mut scores: HashMap<&str, u32> = HashMap::new();',
  '    scores.insert("alice", 92);',
  '    scores.insert("bob", 78);',
  '    scores.insert("carol", 85);',
  '',
  '    let mut total = 0;',
  '    for (name, score) in &scores {',
  '        println!("{name} => {score}");',
  '        total += score;',
  '    }',
  '',
  '    let average = total / scores.len() as u32;',
  '    println!("average = {average}");',
  '}'
]

const TEXT_RIGHT = [
  '// Comparer sample — right side',
  'use std::collections::HashMap;',
  '',
  'fn main() {',
  '    let mut scores: HashMap<&str, u32> = HashMap::new();',
  '    scores.insert("alice", 92);',
  '    scores.insert("bob", 81);',
  '    scores.insert("carol", 85);',
  '    scores.insert("dave", 64);',
  '',
  '    let mut total: u32 = 0;',
  '    for (name, score) in &scores {',
  '        println!("{name} -> {score}");',
  '        total += *score;',
  '    }',
  '',
  '    let average = if scores.is_empty() { 0 } else { total / scores.len() as u32 };',
  '    println!("average = {average}");',
  '}'
]

function spanOn(line: string, needle: string): { s: number; e: number }[] {
  const i = line.indexOf(needle)
  if (i < 0) return []
  const chars = Array.from(line.slice(0, i)).length
  return [{ s: chars, e: chars + Array.from(needle).length }]
}

const textRows = (() => {
  const eq = (l: number, r: number) => ({ l, r, k: 'equal', ls: [], rs: [] })
  return [
    { l: 1, r: 1, k: 'replace', ls: spanOn(TEXT_LEFT[0], 'left side'), rs: spanOn(TEXT_RIGHT[0], 'right side') },
    eq(2, 2),
    eq(3, 3),
    eq(4, 4),
    eq(5, 5),
    eq(6, 6),
    { l: 7, r: 7, k: 'replace', ls: spanOn(TEXT_LEFT[6], '78'), rs: spanOn(TEXT_RIGHT[6], '81') },
    eq(8, 8),
    { l: null, r: 9, k: 'insert', ls: [], rs: [] },
    eq(9, 10),
    {
      l: 10,
      r: 11,
      k: 'replace',
      ls: spanOn(TEXT_LEFT[9], 'mut total = 0'),
      rs: spanOn(TEXT_RIGHT[10], 'mut total: u32 = 0')
    },
    eq(11, 12),
    { l: 12, r: 13, k: 'replace', ls: spanOn(TEXT_LEFT[11], '=>'), rs: spanOn(TEXT_RIGHT[12], '->') },
    {
      l: 13,
      r: 14,
      k: 'replace',
      ls: spanOn(TEXT_LEFT[12], '+= score'),
      rs: spanOn(TEXT_RIGHT[13], '+= *score')
    },
    eq(14, 15),
    eq(15, 16),
    {
      l: 16,
      r: 17,
      k: 'replace',
      ls: spanOn(TEXT_LEFT[15], 'total / scores.len() as u32'),
      rs: spanOn(TEXT_RIGHT[16], 'if scores.is_empty() { 0 } else { total / scores.len() as u32 }')
    },
    eq(17, 18),
    eq(18, 19)
  ]
})()

const folderEntries = (() => {
  const mk = (rel: string, isDir: boolean, status: string, ls: number | null, rs: number | null, mtime = 1732600000000) => ({
    rel,
    name: rel.split('/').pop(),
    depth: rel.split('/').length - 1,
    isDir,
    status,
    left: ls === null ? null : { size: ls, mtime, isDir },
    right: rs === null ? null : { size: rs, mtime: mtime + 3600_000, isDir }
  })
  return [
    mk('docs', true, 'differ', 0, 0),
    mk('docs/readme.md', false, 'differ', 52, 61),
    mk('src', true, 'same', 0, 0),
    mk('src/main.rs', false, 'same', 64, 64),
    mk('src/util.rs', false, 'differ', 48, 96),
    mk('data.bin', false, 'differ', 400, 420),
    mk('only-left.txt', false, 'leftOnly', 22, null),
    mk('only-right.txt', false, 'rightOnly', null, 24),
    mk('same.txt', false, 'same', 18, 18),
    mk('extra', true, 'rightOnly', null, 0),
    mk('extra/note.txt', false, 'rightOnly', null, 12)
  ]
})()

const tableFixture = {
  leftRows: [
    ['id', 'name', 'score', 'team'],
    ['1', 'Alice', '92', 'blue'],
    ['2', 'Bob', '78', 'blue'],
    ['3', 'Carol', '85', 'red'],
    ['4', 'Dan', '61', 'red']
  ],
  rightRows: [
    ['id', 'name', 'score', 'team'],
    ['1', 'Alice', '92', 'blue'],
    ['2', 'Bob', '81', 'green'],
    ['3', 'Carol', '85', 'red'],
    ['4', 'Erin', '73', 'red'],
    ['5', 'Dan', '61', 'red']
  ],
  rows: [
    { l: 0, r: 0, k: 'equal', cells: [] },
    { l: 1, r: 1, k: 'equal', cells: [] },
    { l: 2, r: 2, k: 'replace', cells: [2, 3] },
    { l: 3, r: 3, k: 'equal', cells: [] },
    { l: 4, r: 4, k: 'replace', cells: [1, 2] },
    { l: null, r: 5, k: 'insert', cells: [] }
  ],
  leftDelimiter: '逗号',
  rightDelimiter: '逗号',
  leftEncoding: 'UTF-8',
  rightEncoding: 'UTF-8',
  cols: 4,
  equal: 3,
  modified: 2,
  inserted: 1,
  deleted: 0
}

const mergeFixture = {
  rows: [
    { l: 'fn main() {', c: 'fn main() {', r: 'fn main() {', ln: 1, cn: 1, rn: 1, k: 'equal' },
    { l: '    let mut total = 0;', c: '    let mut total = 0;', r: '    let mut total: u32 = 0;', ln: 2, cn: 2, rn: 2, k: 'rightChanged' },
    { l: '    for x in 0..10 {', c: '    for x in 0..10 {', r: '    for x in 0..10 {', ln: 3, cn: 3, rn: 3, k: 'equal' },
    { l: '        total += x;', c: '        total += x;', r: '        total += x;', ln: 4, cn: 4, rn: 4, k: 'equal' },
    { l: '    }', c: '    }', r: '    }', ln: 5, cn: 5, rn: 5, k: 'equal' },
    { l: '    println!("{}", total);', c: '    println!("{}", total);', r: '    println!("total = {}", total);', ln: 6, cn: 6, rn: 6, k: 'leftChanged' },
    { l: '    println!("done");', c: '    println!("done");', r: '    println!("finished");', ln: 7, cn: 7, rn: 7, k: 'conflict' },
    { l: '}', c: '}', r: '}', ln: 8, cn: 8, rn: 8, k: 'equal' }
  ],
  conflicts: 1,
  leftChanges: 1,
  rightChanges: 1,
  centerPath: `${ROOT}/files/center.rs`,
  centerEncoding: 'UTF-8',
  centerEol: 'LF'
}

const hexBytes = (seed: number, size: number) => {
  const out: number[] = []
  let s = seed
  for (let i = 0; i < size; i++) {
    s = (s * 1103515245 + 12345) & 0x7fffffff
    out.push(s % 256)
  }
  return out
}
const HEX_L = hexBytes(7, 4096)
const HEX_R = hexBytes(7, 4096)
for (let i = 40; i < 64; i++) HEX_R[i] = HEX_L[i] ^ 0x2a

const svgImage = (label: string, color: string) =>
  'data:image/svg+xml,' +
  encodeURIComponent(
    `<svg xmlns="http://www.w3.org/2000/svg" width="520" height="340">
      <defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1">
        <stop offset="0" stop-color="${color}"/><stop offset="1" stop-color="#123"/>
      </linearGradient></defs>
      <rect width="520" height="340" fill="url(#g)"/>
      <circle cx="150" cy="120" r="66" fill="#ffffff" opacity="0.22"/>
      <rect x="210" y="180" width="230" height="70" rx="12" fill="#ffffff" opacity="0.18"/>
      <text x="26" y="316" fill="#ffffff" font-family="Segoe UI" font-size="20">${label}</text>
    </svg>`
  )

let toggle = false
const nextPath = (dir: boolean) => {
  toggle = !toggle
  if (dir) return toggle ? `${ROOT}/left` : `${ROOT}/right`
  return toggle ? `${ROOT}/files/left.rs` : `${ROOT}/files/right.rs`
}

const loaded = (path: string, lines: string[]) => ({
  path,
  name: path.split(/[\\/]/).pop(),
  encoding: 'UTF-8',
  eol: 'LF',
  size: lines.join('\n').length,
  binary: false,
  lines
})

const compactText = {
  total: textRows.length,
  diffs: textRows
    .map((r: any, i: number) => ({ ...r, idx: i }))
    .filter((r: any) => r.k !== 'equal')
}

const handlers: Record<string, (args: any) => any> = {
  app_meta: () => ({ version: '0.1.0', platform: 'windows', arch: 'x86_64', tauri: '2' }),

  compare_text: (a) => ({
    left: loaded(a.left, TEXT_LEFT),
    right: loaded(a.right, TEXT_RIGHT),
    ...compactText,
    stats: { equal: 12, modified: 5, inserted: 1, deleted: 0 }
  }),

  preview_text: (a) => loaded(a.path, TEXT_LEFT),

  compare_folders: (a) => ({
    leftRoot: a.left,
    rightRoot: a.right,
    elapsedMs: 23,
    entries: folderEntries,
    stats: {
      total: folderEntries.length,
      same: 3,
      differ: 4,
      leftOnly: 1,
      rightOnly: 3,
      conflict: 0,
      leftSize: 604,
      rightSize: 653,
      leftFiles: 6,
      rightFiles: 6
    }
  }),

  hex_read: (a) => ({
    offset: a.req.offset,
    left: HEX_L.slice(a.req.offset, a.req.offset + a.req.len),
    right: HEX_R.slice(a.req.offset, a.req.offset + a.req.len),
    leftSize: 4096,
    rightSize: 4096
  }),
  hex_stats: () => ({ leftSize: 4096, rightSize: 4096, differingBytes: 24, firstDiff: 40 }),
  hex_seek: () => 40,

  compare_tables: () => tableFixture,
  compare_merge: () => mergeFixture,
  sync_text_block: (a) => ({
    target: a.req.target === 'left' ? a.req.left : a.req.right,
    applied: 1,
    bytes: 32,
    backup: `${a.req.target === 'left' ? a.req.left : a.req.right}.comparer.bak`
  }),

  copy_path: () => ({ files: 1, dirs: 0, bytes: 12 }),
  delete_path: () => null,
  write_text_file: () => 1,
  remote_fetch: (a) => ({
    path: `D:/tmp/remote-${a.req.scheme}-${Date.now()}.txt`,
    name: a.req.path.split('/').pop() || 'remote.txt',
    size: 1024
  }),
  remote_list: (a) => {
    const base = String(a.req.path || '/').replace(/\/$/, '')
    return [
      { name: 'docs', path: `${base}/docs`, isDir: true, size: 0 },
      { name: 'readme.txt', path: `${base}/readme.txt`, isDir: false, size: 1024 }
    ]
  },
  remote_fetch_tree: (a) => ({
    path: `D:/tmp/remote-tree-${Date.now()}`,
    name: a.req.path.split('/').filter(Boolean).pop() || 'remote',
    size: 1024,
    fileCount: 2
  }),
  save_text_lines: (a) => ({ path: a.req.path, bytes: 128, backup: `${a.req.path}.comparer.bak`, encoding: 'UTF-8', eol: 'LF' }),
  image_diff: () => ({
    path: '',
    changed: 0,
    width: 0,
    height: 0,
    leftWidth: 0,
    leftHeight: 0,
    rightWidth: 0,
    rightHeight: 0,
    sameSize: true
  }),
  path_exists: () => true,

  detect_paths: (a) =>
    (a.paths as string[]).map((p) => {
      const ext = (p.split('.').pop() || '').toLowerCase()
      const kind =
        ['png', 'jpg', 'jpeg', 'bmp', 'gif', 'webp'].includes(ext)
          ? 'image'
          : ['csv', 'tsv', 'xlsx', 'xls', 'xlsm', 'ods'].includes(ext)
            ? 'table'
            : ['docx', 'pptx'].includes(ext)
              ? 'office'
              : ext === 'pdf'
                ? 'pdf'
                : ['bin', 'exe', 'dll'].includes(ext)
                  ? 'hex'
                  : 'text'
      return {
        path: p,
        name: p.split(/[\\/]/).pop() || p,
        size: 1024,
        mtime: Date.now(),
        isDir: false,
        kind,
        detail: kind === 'text' ? 'TXT 文本' : kind
      }
    }),
  detect_pair: (a) => {
    const ext = (p: string) => (p.split('.').pop() || '').toLowerCase()
    if (['png', 'jpg', 'jpeg', 'bmp'].includes(ext(a.left))) return 'image'
    if (['csv', 'tsv'].includes(ext(a.left))) return 'table'
    if (['docx', 'xlsx', 'pptx', 'pdf'].includes(ext(a.left))) return 'doc'
    return 'text'
  },
  quick_compare: (a) =>
    (a.paths as string[]).map((p, i) => ({
      path: p,
      name: p.split(/[\\/]/).pop() || p,
      size: 1200 + i * 40,
      mtime: Date.now() - i * 86400000,
      isDir: false,
      kind: 'text',
      detail: 'Rust 文本',
      sameAsBase: i % 3 === 0
    })),
  compare_documents: (a) => ({
    left: loaded(a.left, TEXT_LEFT),
    right: loaded(a.right, TEXT_RIGHT),
    ...compactText,
    stats: { equal: 12, modified: 5, inserted: 1, deleted: 0 }
  }),
  paths_exist: (a) => (a.paths as string[]).map(() => true),
  shell_menu_status: () => ({ registered: false, currentExe: 'C:/Comparer/comparer.exe', registeredExe: null }),
  shell_menu_set: (a) => !!a.enable,
  take_cli_paths: () => [],

  'plugin:dialog|open': (a) => nextPath(!!a?.options?.directory),
  'plugin:dialog|save': () => `${ROOT}/files/merged.rs`,
  'plugin:window|is_maximized': () => false,
  'plugin:window|minimize': () => null,
  'plugin:window|toggle_maximize': () => null,
  'plugin:window|close': () => null,
  'plugin:event|listen': () => 1,
  'plugin:event|unlisten': () => null,
  'plugin:opener|reveal_item_in_dir': () => null
}

export function installPreview() {
  const w = window as any
  if (w.__TAURI_INTERNALS__) return
  w.__TAURI_INTERNALS__ = {
    metadata: {
      currentWindow: { label: 'main' },
      currentWebview: { label: 'main', windowLabel: 'main' }
    },
    plugins: {},
    transformCallback: (cb: any) => 1,
    convertFileSrc: (path: string) =>
      path.includes('left') || path.includes('demo-a') ? svgImage('left image', '#3d8bfd') : svgImage('right image', '#38bfa6'),
    invoke: async (cmd: string, args: any) => {
      const h = handlers[cmd]
      if (h) return h(args ?? {})
      console.warn('[preview] unhandled command:', cmd)
      return null
    }
  }
}
