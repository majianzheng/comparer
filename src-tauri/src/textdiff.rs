//! Text comparison: encoding sniffing, line diff (Patience) and intra-line
//! character diff. The heavy lifting stays in Rust so the UI thread only paints.

use serde::{Deserialize, Serialize};
use similar::{capture_diff_slices, Algorithm, DiffOp};
use std::fs;
use std::path::Path;

const MAX_BYTES: u64 = 512 * 1024 * 1024;
const INLINE_CHAR_LIMIT: usize = 3000;
const INLINE_PAIR_LIMIT: usize = 4000;

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct TextOptions {
    pub ignore_whitespace: bool,
    pub ignore_case: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Span {
    pub s: u32,
    pub e: u32,
}

impl Span {
    fn new(s: usize, e: usize) -> Self {
        Span {
            s: s as u32,
            e: e as u32,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LoadedText {
    pub path: String,
    pub name: String,
    pub encoding: String,
    pub eol: String,
    /// 每一行自己的行尾类型（CRLF / LF / CR / 空）
    #[serde(default)]
    pub eols: Vec<String>,
    pub size: u64,
    pub binary: bool,
    pub trailing_newline: bool,
    /// 最长一行的显示列数（CJK 记 2），前端据此算横向滚动宽度
    pub max_cols: u32,
    pub lines: Vec<String>,
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum RowKind {
    Equal,
    Delete,
    Insert,
    Replace,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiffRow {
    pub l: Option<u32>,
    pub r: Option<u32>,
    pub k: RowKind,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub ls: Vec<Span>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub rs: Vec<Span>,
    /// 两侧差异只是空白字符（空格/制表/零宽），需要前端显式标出来
    #[serde(skip_serializing_if = "is_false")]
    pub ws_only: bool,
}

fn is_false(v: &bool) -> bool {
    !*v
}

#[derive(Debug, Default, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TextStats {
    pub equal: u32,
    pub modified: u32,
    pub inserted: u32,
    pub deleted: u32,
}

/// 传输用：只带差异行 + 总行数，等值行由前端按序号补齐。
/// 20 万行的文件因此从 ~30 MB JSON 降到几百 KB。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiffRowOut {
    pub idx: u32,
    pub l: Option<u32>,
    pub r: Option<u32>,
    pub k: RowKind,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub ls: Vec<Span>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub rs: Vec<Span>,
    #[serde(skip_serializing_if = "is_false")]
    pub ws_only: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompactResult {
    pub left: LoadedText,
    pub right: LoadedText,
    pub total: u32,
    pub diffs: Vec<DiffRowOut>,
    pub stats: TextStats,
}

pub fn pack_rows(rows: Vec<DiffRow>) -> (u32, Vec<DiffRowOut>) {
    let total = rows.len() as u32;
    let diffs = rows
        .into_iter()
        .enumerate()
        .filter(|(_, r)| !matches!(r.k, RowKind::Equal))
        .map(|(idx, r)| DiffRowOut {
            idx: idx as u32,
            l: r.l,
            r: r.r,
            k: r.k,
            ls: r.ls,
            rs: r.rs,
            ws_only: r.ws_only,
        })
        .collect();
    (total, diffs)
}

pub fn compact(res: TextCompareResult) -> CompactResult {
    let (total, diffs) = pack_rows(res.rows);
    CompactResult { left: res.left, right: res.right, total, diffs, stats: res.stats }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TextCompareResult {
    pub left: LoadedText,
    pub right: LoadedText,
    pub rows: Vec<DiffRow>,
    pub stats: TextStats,
}

fn is_wide(c: char) -> bool {
    matches!(c as u32,
        0x1100..=0x115F
        | 0x2E80..=0xA4CF
        | 0xAC00..=0xD7A3
        | 0xF900..=0xFAFF
        | 0xFE30..=0xFE6F
        | 0xFF00..=0xFF60
        | 0xFFE0..=0xFFE6
        | 0x1F300..=0x1F64F
        | 0x1F900..=0x1F9FF
        | 0x20000..=0x3FFFD)
}

pub(crate) fn display_width(line: &str) -> usize {
    let mut w = 0usize;
    for c in line.chars() {
        w += match c {
            '\t' => 4,
            c if is_wide(c) => 2,
            _ => 1,
        };
    }
    w
}

fn max_cols(lines: &[String]) -> u32 {
    lines.iter().map(|l| display_width(l)).max().unwrap_or(0).min(20000) as u32
}

fn is_binary(bytes: &[u8]) -> bool {
    let probe = &bytes[..bytes.len().min(8192)];
    probe.iter().any(|b| *b == 0)
}

pub(crate) fn decode(bytes: &[u8]) -> (String, String) {
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return (
            encoding_rs::UTF_8
                .decode_without_bom_handling(&bytes[3..])
                .0
                .into_owned(),
            "UTF-8 BOM".into(),
        );
    }
    if bytes.starts_with(&[0xFF, 0xFE]) {
        let (s, _, _) = encoding_rs::UTF_16LE.decode(&bytes[2..]);
        return (s.into_owned(), "UTF-16 LE".into());
    }
    if bytes.starts_with(&[0xFE, 0xFF]) {
        let (s, _, _) = encoding_rs::UTF_16BE.decode(&bytes[2..]);
        return (s.into_owned(), "UTF-16 BE".into());
    }
    if let Ok(s) = std::str::from_utf8(bytes) {
        return (s.to_string(), "UTF-8".into());
    }
    let mut det = chardetng::EncodingDetector::new();
    det.feed(bytes, true);
    let enc = det.guess(None, true);
    let (s, _, _) = enc.decode(bytes);
    (s.into_owned(), enc.name().to_string())
}

fn detect_eol(text: &str) -> &'static str {
    let crlf = text.matches("\r\n").count();
    let lf = text.matches('\n').count() - crlf;
    let cr = text.matches('\r').count() - crlf;
    if crlf >= lf && crlf >= cr && crlf > 0 {
        "CRLF"
    } else if lf >= cr && lf > 0 {
        "LF"
    } else if cr > 0 {
        "CR"
    } else {
        "LF"
    }
}

/// 切行的同时记住每一行真正的行尾，供前端把 CR / LF 分别画出来。
/// 混合行尾的文件很常见（拼接日志、跨平台编辑），只看文件级 eol 会骗人。
pub(crate) fn split_lines_with_eol(text: &str) -> (Vec<String>, Vec<String>) {
    // 关键：行尾约定以文件为准。只要文件里有 \n，\n 才是换行符，
    // 孤立的 \r 属于「行内容」（日志里真有这种字节），绝不能当换行切开——
    // 否则两个唯一差别就是一个孤立 \r 的文件会被误判成完全相同。
    let mut lines: Vec<String> = Vec::new();
    let mut eols: Vec<String> = Vec::new();
    if text.contains('\n') {
        for part in text.split('\n') {
            if let Some(s) = part.strip_suffix('\r') {
                lines.push(s.to_string());
                eols.push("CRLF".into());
            } else {
                lines.push(part.to_string());
                eols.push("LF".into());
            }
        }
        if text.ends_with('\n') {
            // split('\n') 的最后一个元素在文本以换行结尾时是空串，去掉它
            if lines.len() > 1 {
                lines.pop();
                eols.pop();
            }
        } else if let Some(last) = eols.last_mut() {
            // 末行没有行尾符（前面的 \n 属于上一行）
            *last = String::new();
        }
    } else if text.contains('\r') {
        // 只有整个文件都没有 \n 时，\r 才是行尾（老式 Mac 文本）
        let parts: Vec<&str> = text.split('\r').collect();
        for (i, part) in parts.iter().enumerate() {
            if i + 1 == parts.len() && part.is_empty() {
                break;
            }
            lines.push((*part).to_string());
            eols.push("CR".into());
        }
        if !text.ends_with('\r') {
            if let Some(last) = eols.last_mut() {
                *last = String::new();
            }
        }
    }
    if lines.is_empty() {
        lines.push(text.to_string());
        eols.push(String::new());
    }
    (lines, eols)
}

fn ends_with_newline(text: &str) -> bool {
    text.ends_with('\n') || text.ends_with('\r')
}

/// 已解析文本的缓存：切换「忽略空白/大小写」时不必重新读盘、解码、切行。
fn text_cache() -> &'static std::sync::Mutex<std::collections::HashMap<String, (u64, u64, std::sync::Arc<LoadedText>)>> {
    static CACHE: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<String, (u64, u64, std::sync::Arc<LoadedText>)>>,
    > = std::sync::OnceLock::new();
    CACHE.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

fn stamp(path: &str) -> (u64, u64) {
    match fs::metadata(path) {
        Ok(m) => {
            let t = m
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0);
            (t, m.len())
        }
        Err(_) => (0, 0),
    }
}

/// 返回共享句柄：20 万行文本 clone 一次要上百毫秒，切换选项时没必要付这个成本。
pub fn load_cached(path: &str) -> Result<std::sync::Arc<LoadedText>, String> {
    let (mtime, size) = stamp(path);
    if let Ok(g) = text_cache().lock() {
        if let Some((m, s, lt)) = g.get(path) {
            if *m == mtime && *s == size {
                return Ok(lt.clone());
            }
        }
    }
    let lt = std::sync::Arc::new(load(path)?);
    if let Ok(mut g) = text_cache().lock() {
        if g.len() > 8 {
            g.clear();
        }
        g.insert(path.to_string(), (mtime, size, lt.clone()));
    }
    Ok(lt)
}

/// 写回文件后必须让缓存失效：同一秒内的改动 mtime 可能不变。
pub fn invalidate(path: &str) {
    if let Ok(mut g) = text_cache().lock() {
        g.remove(path);
    }
}

/// 选项切换专用：复用缓存文本，只返回差异行。
pub fn recompare(left_path: &str, right_path: &str, opts: &TextOptions) -> Result<(u32, Vec<DiffRowOut>, TextStats), String> {
    let l = load_cached(left_path)?;
    let r = load_cached(right_path)?;
    let (rows, stats) = diff_rows(&l, &r, opts);
    let (total, diffs) = pack_rows(rows);
    Ok((total, diffs, stats))
}

pub fn load(path: &str) -> Result<LoadedText, String> {
    let p = Path::new(path);
    let meta = fs::metadata(p).map_err(|e| format!("无法访问文件：{e}"))?;
    if meta.is_dir() {
        return Err("目标是文件夹，请选择文件".into());
    }
    if meta.len() > MAX_BYTES {
        return Err(format!(
            "文件过大（{:.1} MB），请改用十六进制比较",
            meta.len() as f64 / 1048576.0
        ));
    }
    let bytes = fs::read(p).map_err(|e| format!("读取失败：{e}"))?;
    let binary = is_binary(&bytes);
    let (text, encoding) = decode(&bytes);
    let eol = detect_eol(&text).to_string();
    let trailing_newline = ends_with_newline(&text);
    let (lines, eols) = split_lines_with_eol(&text);
    let cols = max_cols(&lines);
    let name = p
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| path.to_string());
    Ok(LoadedText {
        path: path.to_string(),
        name,
        encoding,
        eol,
        eols,
        size: meta.len(),
        binary,
        trailing_newline,
        max_cols: cols,
        lines,
    })
}

fn normalize(line: &str, opts: &TextOptions) -> String {
    let mut s = if opts.ignore_whitespace {
        line.split_whitespace().collect::<Vec<_>>().join(" ")
    } else {
        line.trim_end_matches(['\r', '\n']).to_string()
    };
    if opts.ignore_case {
        s = s.to_lowercase();
    }
    s
}

fn merge_spans(mut spans: Vec<Span>) -> Vec<Span> {
    if spans.len() < 2 {
        return spans;
    }
    spans.sort_by_key(|s| s.s);
    let mut out: Vec<Span> = Vec::with_capacity(spans.len());
    for sp in spans {
        if let Some(last) = out.last_mut() {
            if sp.s <= last.e {
                last.e = last.e.max(sp.e);
                continue;
            }
        }
        out.push(sp);
    }
    out
}

/// 两行去掉所有空白后完全相同 → 差异不可见，前端需要显式标记。
fn is_whitespace_only_diff(a: &str, b: &str) -> bool {
    if a == b {
        return false;
    }
    let strip = |s: &str| -> String {
        s.chars()
            .filter(|c| !c.is_whitespace() && !is_invisible(*c))
            .collect()
    };
    strip(a) == strip(b)
}

fn is_invisible(c: char) -> bool {
    matches!(c, '\u{200B}' | '\u{200C}' | '\u{200D}' | '\u{FEFF}' | '\u{00AD}')
}

/// Character level diff used to highlight what changed inside a replaced line.
fn inline_spans(a: &str, b: &str) -> (Vec<Span>, Vec<Span>) {
    let ac: Vec<char> = a.chars().collect();
    let bc: Vec<char> = b.chars().collect();
    if ac.len() > INLINE_CHAR_LIMIT || bc.len() > INLINE_CHAR_LIMIT {
        return (Vec::new(), Vec::new());
    }
    if ac.is_empty() || bc.is_empty() {
        return (Vec::new(), Vec::new());
    }
    let mut ls = Vec::new();
    let mut rs = Vec::new();
    for op in capture_diff_slices(Algorithm::Myers, &ac, &bc) {
        match op {
            DiffOp::Equal { .. } => {}
            DiffOp::Delete {
                old_index, old_len, ..
            } => ls.push(Span::new(old_index, old_index + old_len)),
            DiffOp::Insert {
                new_index, new_len, ..
            } => rs.push(Span::new(new_index, new_index + new_len)),
            DiffOp::Replace {
                old_index,
                old_len,
                new_index,
                new_len,
            } => {
                ls.push(Span::new(old_index, old_index + old_len));
                rs.push(Span::new(new_index, new_index + new_len));
            }
        }
    }
    (merge_spans(ls), merge_spans(rs))
}

pub fn compare(left_path: &str, right_path: &str, opts: &TextOptions) -> Result<TextCompareResult, String> {
    compare_loaded(load(left_path)?, load(right_path)?, opts)
}

/// Compare two already-decoded texts (used by Office/PDF extraction too).
pub fn compare_loaded(
    left: LoadedText,
    right: LoadedText,
    opts: &TextOptions,
) -> Result<TextCompareResult, String> {
    let (rows, stats) = diff_rows(&left, &right, opts);
    Ok(TextCompareResult { left, right, rows, stats })
}

/// 只算差异行，不带原始文本（选项切换时复用已加载文件，省掉几十 MB 的 IPC）。
pub fn diff_rows(left: &LoadedText, right: &LoadedText, opts: &TextOptions) -> (Vec<DiffRow>, TextStats) {
    let lk: Vec<String> = left.lines.iter().map(|l| normalize(l, opts)).collect();
    let rk: Vec<String> = right.lines.iter().map(|l| normalize(l, opts)).collect();

    let ops = capture_diff_slices(Algorithm::Patience, &lk, &rk);

    let mut rows: Vec<DiffRow> = Vec::with_capacity(lk.len().max(rk.len()) + 8);
    let mut stats = TextStats::default();
    let mut inline_budget = INLINE_PAIR_LIMIT;

    for op in ops {
        match op {
            DiffOp::Equal {
                old_index,
                new_index,
                len,
            } => {
                for i in 0..len {
                    rows.push(DiffRow {
                        l: Some((old_index + i) as u32 + 1),
                        r: Some((new_index + i) as u32 + 1),
                        k: RowKind::Equal,
                        ls: Vec::new(),
                        rs: Vec::new(),
                        ws_only: false,
                    });
                }
                stats.equal += len as u32;
            }
            DiffOp::Delete {
                old_index, old_len, ..
            } => {
                for i in 0..old_len {
                    rows.push(DiffRow {
                        l: Some((old_index + i) as u32 + 1),
                        r: None,
                        k: RowKind::Delete,
                        ls: Vec::new(),
                        rs: Vec::new(),
                        ws_only: false,
                    });
                }
                stats.deleted += old_len as u32;
            }
            DiffOp::Insert {
                new_index, new_len, ..
            } => {
                for i in 0..new_len {
                    rows.push(DiffRow {
                        l: None,
                        r: Some((new_index + i) as u32 + 1),
                        k: RowKind::Insert,
                        ls: Vec::new(),
                        rs: Vec::new(),
                        ws_only: false,
                    });
                }
                stats.inserted += new_len as u32;
            }
            DiffOp::Replace {
                old_index,
                old_len,
                new_index,
                new_len,
            } => {
                let pair = old_len.min(new_len);
                for i in 0..pair {
                    let li = old_index + i;
                    let ri = new_index + i;
                    let (mut ls, mut rs) = if inline_budget > 0 {
                        inline_budget -= 1;
                        inline_spans(&left.lines[li], &right.lines[ri])
                    } else {
                        (Vec::new(), Vec::new())
                    };
                    // 行内区间为空但两行确实不同（超长行/预算耗尽）：整行高亮，
                    // 否则用户会看到「有差异但完全找不到哪里不同」。
                    if ls.is_empty() && rs.is_empty() {
                        let lc = left.lines[li].chars().count();
                        let rc = right.lines[ri].chars().count();
                        if lc > 0 || rc > 0 {
                            ls.push(Span::new(0, lc));
                            rs.push(Span::new(0, rc));
                        }
                    }
                    let ws_only = is_whitespace_only_diff(&left.lines[li], &right.lines[ri]);
                    rows.push(DiffRow {
                        l: Some(li as u32 + 1),
                        r: Some(ri as u32 + 1),
                        k: RowKind::Replace,
                        ls,
                        rs,
                        ws_only,
                    });
                    stats.modified += 1;
                }
                for i in pair..old_len {
                    rows.push(DiffRow {
                        l: Some((old_index + i) as u32 + 1),
                        r: None,
                        k: RowKind::Delete,
                        ls: Vec::new(),
                        rs: Vec::new(),
                        ws_only: false,
                    });
                    stats.deleted += 1;
                }
                for i in pair..new_len {
                    rows.push(DiffRow {
                        l: None,
                        r: Some((new_index + i) as u32 + 1),
                        k: RowKind::Insert,
                        ls: Vec::new(),
                        rs: Vec::new(),
                        ws_only: false,
                    });
                    stats.inserted += 1;
                }
            }
        }
    }

    (rows, stats)
}

/// Preview used by the folder view when a single file is selected.
pub fn preview(path: &str, max_lines: usize) -> Result<LoadedText, String> {
    let mut loaded = load(path)?;
    if loaded.lines.len() > max_lines {
        loaded.lines.truncate(max_lines);
    }
    Ok(loaded)
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncRequest {
    pub left: String,
    pub right: String,
    pub target: String,
    pub row: u32,
    /// true = 只同步这一行，false = 同步整段连续差异
    #[serde(default)]
    pub single: bool,
    #[serde(default)]
    pub options: TextOptions,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncResult {
    pub target: String,
    pub applied: u32,
    pub bytes: u64,
    pub backup: Option<String>,
    /// 若目标侧是远程取回的临时文件，回写后这里给出远端路径。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote: Option<String>,
}

fn eol_str(eol: &str) -> &'static str {
    match eol {
        "CRLF" => "\r\n",
        "CR" => "\r",
        _ => "\n",
    }
}

fn encode_like(text: &str, encoding: &str) -> Vec<u8> {
    if encoding.starts_with("UTF-8") {
        let mut out = Vec::with_capacity(text.len() + 3);
        if encoding.contains("BOM") {
            out.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
        }
        out.extend_from_slice(text.as_bytes());
        return out;
    }
    if encoding.starts_with("UTF-16") {
        let enc = if encoding.contains("BE") {
            encoding_rs::UTF_16BE
        } else {
            encoding_rs::UTF_16LE
        };
        let (bytes, _, _) = enc.encode(text);
        let mut out = Vec::with_capacity(bytes.len() + 2);
        if encoding.contains("BE") {
            out.extend_from_slice(&[0xFE, 0xFF]);
        } else {
            out.extend_from_slice(&[0xFF, 0xFE]);
        }
        out.extend_from_slice(&bytes);
        return out;
    }
    let enc = encoding_rs::Encoding::for_label(encoding.as_bytes()).unwrap_or(encoding_rs::UTF_8);
    let (bytes, _, _) = enc.encode(text);
    bytes.into_owned()
}

/// Replaces one diff block on `target` with the opposite side's content and
/// writes the result back to disk, keeping the original encoding, EOL style and
/// trailing-newline convention.
pub fn sync_block(req: &SyncRequest) -> Result<SyncResult, String> {
    let res = compare(&req.left, &req.right, &req.options)?;
    let rows = &res.rows;
    let idx = req.row as usize;
    if idx >= rows.len() {
        return Err("定位失败：行号超出范围".into());
    }
    if matches!(rows[idx].k, RowKind::Equal) {
        return Err("当前行没有差异".into());
    }

    let mut start = idx;
    let mut end = idx;
    if !req.single {
        while start > 0 && !matches!(rows[start - 1].k, RowKind::Equal) {
            start -= 1;
        }
        while end + 1 < rows.len() && !matches!(rows[end + 1].k, RowKind::Equal) {
            end += 1;
        }
    }

    let to_left = req.target == "left";
    let (target_side, source_side) = if to_left {
        (&res.left, &res.right)
    } else {
        (&res.right, &res.left)
    };

    let target_index = |r: &DiffRow| -> Option<usize> {
        let v = if to_left { r.l } else { r.r };
        v.map(|n| n as usize - 1)
    };
    let source_index = |r: &DiffRow| -> Option<usize> {
        let v = if to_left { r.r } else { r.l };
        v.map(|n| n as usize - 1)
    };

    let block_targets: Vec<usize> = rows[start..=end].iter().filter_map(|r| target_index(r)).collect();
    let block_min = block_targets.iter().copied().min();
    let block_max = block_targets.iter().copied().max();
    // Where the block sits inside the target line array. A pure insertion block
    // has no target lines of its own, so it is anchored to the next row that does
    // (or to the end of the file).
    let insert_at = match block_min {
        Some(m) => m,
        None => rows[end + 1..]
            .iter()
            .find_map(|r| target_index(r))
            .unwrap_or(target_side.lines.len()),
    };

    let mut out: Vec<String> = Vec::with_capacity(target_side.lines.len() + 8);
    let mut cursor = 0usize;

    for (i, row) in rows.iter().enumerate() {
        if i == start {
            while cursor < insert_at.min(target_side.lines.len()) {
                out.push(target_side.lines[cursor].clone());
                cursor += 1;
            }
            for r in rows.iter().take(end + 1).skip(start) {
                if let Some(si) = source_index(r) {
                    if let Some(line) = source_side.lines.get(si) {
                        out.push(line.clone());
                    }
                }
            }
            if let Some(mx) = block_max {
                cursor = (mx + 1).min(target_side.lines.len());
            }
            continue;
        }
        if i > start && i <= end {
            continue;
        }
        if let Some(ti) = target_index(row) {
            while cursor < ti {
                out.push(target_side.lines[cursor].clone());
                cursor += 1;
            }
        }
    }
    while cursor < target_side.lines.len() {
        out.push(target_side.lines[cursor].clone());
        cursor += 1;
    }

    let eol = eol_str(&target_side.eol);
    let mut text = out.join(eol);
    if target_side.trailing_newline && !text.is_empty() {
        text.push_str(eol);
    }
    let bytes = encode_like(&text, &target_side.encoding);

    // Keep a one-shot backup next to the file so a mis-click is recoverable.
    let backup_path = format!("{}.comparer.bak", target_side.path);
    let backup = if Path::new(&target_side.path).exists() {
        fs::copy(&target_side.path, &backup_path)
            .ok()
            .map(|_| backup_path)
    } else {
        None
    };

    fs::write(&target_side.path, &bytes).map_err(|e| format!("写入失败：{e}"))?;
    invalidate(&target_side.path);

    Ok(SyncResult {
        target: target_side.path.clone(),
        applied: (end - start + 1) as u32,
        bytes: bytes.len() as u64,
        backup,
        remote: None,
    })
}

/* ---------------- 手工编辑后保存 ---------------- */

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveRequest {
    pub path: String,
    /// 完整的行数组（不含行尾符）
    pub lines: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveResult {
    pub path: String,
    pub bytes: u64,
    pub backup: Option<String>,
    pub encoding: String,
    pub eol: String,
    /// 若保存的是远程取回的临时文件，回写后这里给出远端路径。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote: Option<String>,
}

/// 用户直接在面板里改了几行后保存：沿用原文件的编码、行尾和结尾换行约定，
/// 并留一份 `.comparer.bak`，避免手滑覆盖掉原文。
pub fn save_lines(req: &SaveRequest) -> Result<SaveResult, String> {
    let meta = load_cached(&req.path).ok();
    let eol_name = meta.as_ref().map(|m| m.eol.clone()).unwrap_or_else(|| "LF".into());
    let enc = meta
        .as_ref()
        .map(|m| m.encoding.clone())
        .unwrap_or_else(|| "UTF-8".into());
    let trailing = meta.as_ref().map(|m| m.trailing_newline).unwrap_or(true);

    let eol = eol_str(&eol_name);
    let mut text = req.lines.join(eol);
    if trailing && !text.is_empty() {
        text.push_str(eol);
    }
    let bytes = encode_like(&text, &enc);

    let backup_path = format!("{}.comparer.bak", req.path);
    let backup = if Path::new(&req.path).exists() {
        fs::copy(&req.path, &backup_path).ok().map(|_| backup_path)
    } else {
        None
    };

    fs::write(&req.path, &bytes).map_err(|e| format!("写入失败：{e}"))?;
    invalidate(&req.path);

    Ok(SaveResult {
        path: req.path.clone(),
        bytes: bytes.len() as u64,
        backup,
        encoding: enc,
        eol: eol_name,
        remote: None,
    })
}


#[cfg(test)]
mod unit_tests {
    use super::*;

    #[test]
    fn normalize_collapses_whitespace_when_requested() {
        let strict = TextOptions::default();
        assert_eq!(normalize("Alpha   Beta", &strict), "Alpha   Beta");

        let opts = TextOptions {
            ignore_whitespace: true,
            ignore_case: true,
        };
        assert_eq!(normalize("Alpha   Beta", &opts), "alpha beta");
        assert_eq!(normalize("第二行   内容", &opts), "第二行 内容");
    }

    #[test]
    fn inline_spans_points_at_changed_characters() {
        let (ls, rs) = inline_spans("value = 78;", "value = 81;");
        assert_eq!(ls.len(), 1);
        assert_eq!(rs.len(), 1);
        let left_text: String = "value = 78;".chars().skip(ls[0].s as usize).take((ls[0].e - ls[0].s) as usize).collect();
        let right_text: String = "value = 81;".chars().skip(rs[0].s as usize).take((rs[0].e - rs[0].s) as usize).collect();
        assert_eq!(left_text, "7");
        assert_eq!(right_text, "1");
    }

    #[test]
    fn inline_spans_handles_cjk_width_without_panicking() {
        let (ls, rs) = inline_spans("中文=A", "中文=B");
        assert_eq!(ls.len(), 1);
        assert_eq!(rs.len(), 1);
        let left_text: String = "中文=A".chars().skip(ls[0].s as usize).take((ls[0].e - ls[0].s) as usize).collect();
        let right_text: String = "中文=B".chars().skip(rs[0].s as usize).take((rs[0].e - rs[0].s) as usize).collect();
        assert_eq!(left_text, "A");
        assert_eq!(right_text, "B");
    }

    #[test]
    fn pack_rows_keeps_only_differences_and_total() {
        let rows = vec![
            DiffRow { l: Some(1), r: Some(1), k: RowKind::Equal, ls: vec![], rs: vec![], ws_only: false },
            DiffRow { l: Some(2), r: None, k: RowKind::Delete, ls: vec![], rs: vec![], ws_only: false },
            DiffRow { l: None, r: Some(2), k: RowKind::Insert, ls: vec![], rs: vec![], ws_only: false },
        ];
        let (total, packed) = pack_rows(rows);
        assert_eq!(total, 3);
        assert_eq!(packed.len(), 2);
        assert_eq!(packed[0].idx, 1);
        assert_eq!(packed[1].idx, 2);
    }
}
