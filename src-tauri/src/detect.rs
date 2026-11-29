//! 拖放/右键打开时的比较类型判定。
//!
//! 判定优先级：目录 → 内容魔数（PDF/图片/Office 都是强特征）→ 扩展名 → 文本特征。
//! 内容优先很重要：把 .txt 改名的二进制文件、没有扩展名的图片都能走对视图。

use serde::Serialize;
use std::io::Read;
use std::path::Path;

pub const IMAGE_EXT: &[&str] = &["png", "jpg", "jpeg", "bmp", "gif", "webp", "ico", "tif", "tiff"];
/// CSV/TSV 与 Excel 都走表格视图：Excel 能按工作表切换、按单元格定位差异
const TABLE_EXT: &[&str] = &["csv", "tsv", "xlsx", "xlsm", "xlsb", "xls", "ods"];
const OFFICE_EXT: &[&str] = &["docx", "pptx", "docm", "pptm"];
const PDF_EXT: &[&str] = &["pdf"];

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PathInfo {
    pub path: String,
    pub name: String,
    pub size: u64,
    pub mtime: u64,
    pub is_dir: bool,
    /// folder | image | pdf | office | table | hex | text
    pub kind: String,
    pub detail: String,
}

fn ext_of(path: &str) -> String {
    Path::new(path)
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default()
}

fn head_bytes(path: &str, n: usize) -> Vec<u8> {
    let mut buf = vec![0u8; n];
    match std::fs::File::open(path) {
        Ok(mut f) => {
            let mut read = 0;
            while read < n {
                match f.read(&mut buf[read..]) {
                    Ok(0) => break,
                    Ok(k) => read += k,
                    Err(_) => break,
                }
            }
            buf.truncate(read);
            buf
        }
        Err(_) => Vec::new(),
    }
}

fn magic_kind(head: &[u8], ext: &str) -> Option<(&'static str, &'static str)> {
    if head.len() >= 4 {
        if &head[0..4] == b"%PDF" {
            return Some(("pdf", "PDF 文档"));
        }
        if head[0..8].starts_with(&[0x89, b'P', b'N', b'G']) {
            return Some(("image", "PNG 图片"));
        }
        if &head[0..3] == [0xFF, 0xD8, 0xFF] {
            return Some(("image", "JPEG 图片"));
        }
        if &head[0..3] == b"GIF" {
            return Some(("image", "GIF 图片"));
        }
        if &head[0..2] == b"BM" && head.len() > 14 {
            return Some(("image", "BMP 图片"));
        }
        if &head[0..2] == b"PK" {
            // ZIP 容器：Office Open XML 也长这样，只能靠扩展名区分
            return match ext {
                "docx" | "docm" => Some(("office", "Word 文档")),
                "xlsx" | "xlsm" | "xlsb" | "ods" => Some(("table", "Excel 工作簿")),
                "pptx" | "pptm" => Some(("office", "PowerPoint 演示文稿")),
                _ => Some(("hex", "ZIP 压缩包")),
            };
        }
        if head[0..4] == [0x52, 0x49, 0x46, 0x46] && head.len() >= 12 {
            if &head[8..12] == b"WEBP" {
                return Some(("image", "WebP 图片"));
            }
        }
    }
    None
}

/// 纯文本判定：有 NUL 直接算二进制；非法 UTF-8 比例过高也算二进制。
fn looks_text(head: &[u8], ext: &str) -> bool {
    if head.is_empty() {
        return true;
    }
    if head.contains(&0) {
        return false;
    }
    // 换行/制表/可打印 ASCII 之外的字节统计（UTF-8 多字节算“可接受”）
    match std::str::from_utf8(head) {
        Ok(_) => true,
        // 头部截断在多字节中间很常见，按 lossy 后的替换字符比例判断
        Err(_) => {
            let lossy = String::from_utf8_lossy(head);
            let bad = lossy.matches('\u{FFFD}').count();
            if bad * 20 > lossy.chars().count() {
                // 明显的二进制；但已知文本扩展名（如 GBK 源码）放宽
                return matches!(
                    ext,
                    "txt" | "md" | "rs" | "ts" | "js" | "json" | "xml" | "html" | "css" | "c" | "h" | "cpp" | "py" | "go" | "java" | "sql" | "yml" | "yaml" | "toml" | "ini" | "log" | "sh" | "bat"
                );
            }
            true
        }
    }
}

pub fn detect(path: &str) -> (String, String) {
    let p = Path::new(path);
    if p.is_dir() {
        return ("folder".into(), "文件夹".into());
    }
    let ext = ext_of(path);
    let head = head_bytes(path, 8192);

    if let Some((k, d)) = magic_kind(&head, &ext) {
        return (k.into(), d.into());
    }
    if PDF_EXT.contains(&ext.as_str()) {
        return ("pdf".into(), "PDF 文档".into());
    }
    if IMAGE_EXT.contains(&ext.as_str()) {
        return ("image".into(), "图片".into());
    }
    if OFFICE_EXT.contains(&ext.as_str()) {
        return ("office".into(), "Office 文档".into());
    }
    if TABLE_EXT.contains(&ext.as_str()) {
        let d = if matches!(ext.as_str(), "csv" | "tsv") { "表格" } else { "Excel 工作簿" };
        return ("table".into(), d.into());
    }
    if matches!(ext.as_str(), "doc" | "ppt") {
        return ("hex".into(), "旧版 Office 97-2003（请另存为 docx/pptx 做文本比较）".into());
    }
    if looks_text(&head, &ext) {
        let d = if ext.is_empty() { "文本".to_string() } else { format!("{} 文本", ext.to_uppercase()) };
        return ("text".into(), d);
    }
    ("hex".into(), "二进制".into())
}

pub fn info(path: &str) -> Result<PathInfo, String> {
    let meta = std::fs::metadata(path).map_err(|e| format!("{}: {}", path, e))?;
    let (kind, detail) = detect(path);
    let name = Path::new(path)
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| path.to_string());
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    Ok(PathInfo {
        path: path.to_string(),
        name,
        size: meta.len(),
        mtime,
        is_dir: meta.is_dir(),
        kind,
        detail,
    })
}

pub fn info_many(paths: Vec<String>) -> Vec<PathInfo> {
    paths.iter().filter_map(|p| info(p).ok()).collect()
}

/// 一对路径该开哪个视图。
pub fn pair_kind(left: &PathInfo, right: &PathInfo) -> String {
    if left.is_dir || right.is_dir {
        return "folder".into();
    }
    // Office 与 PDF 都是「抽文本比较」的同一类，不应因为扩展名不同退化成十六进制
    let is_doc = |k: &str| matches!(k, "office" | "pdf");
    if is_doc(&left.kind) && is_doc(&right.kind) {
        return "doc".into();
    }
    if left.kind == right.kind {
        return match left.kind.as_str() {
            "image" => "image".into(),
            "table" => "table".into(),
            "hex" => "hex".into(),
            _ => "text".into(),
        };
    }
    // 类型不一致时：只要有一侧是二进制/图片，就按十六进制字节比较
    let binary = |k: &str| matches!(k, "hex" | "image" | "pdf" | "office");
    if binary(&left.kind) || binary(&right.kind) {
        "hex".into()
    } else {
        "text".into()
    }
}
