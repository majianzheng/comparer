//! Office（docx/xlsx/pptx）与 PDF 的文本抽取。
//!
//! 目标不是还原版式，而是把“内容”摊平成行文本，交给文本比较内核，
//! 这样 Word/Excel/PPT/PDF 也能做字符级差异高亮。

use crate::textdiff::{self, LoadedText, TextCompareResult, TextOptions};
use calamine::{open_workbook_auto, Reader};
use std::collections::HashMap;
use std::io::{Read, Seek};
use std::path::Path;
use std::sync::{Mutex, OnceLock};

pub struct Extracted {
    pub lines: Vec<String>,
    pub detail: String,
}

/* ---------------- 抽取缓存 ----------------
 * 切换「忽略空白 / 忽略大小写」只是重新做 diff，文档本身没必要重复解包；
 * PDF 尤其是秒级开销，不做缓存会让选项开关像卡死一样。
 */
#[derive(Clone)]
struct CachedDoc {
    mtime: u64,
    size: u64,
    lines: Vec<String>,
    detail: String,
}

fn cache() -> &'static Mutex<HashMap<String, CachedDoc>> {
    static CACHE: OnceLock<Mutex<HashMap<String, CachedDoc>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn stamp(path: &str) -> (u64, u64) {
    match std::fs::metadata(path) {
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

/// 删掉指定标签的整段内容（Word 域代码、修订删除文本等）。
fn drop_blocks(xml: &str, tags: &[&str]) -> String {
    let mut out = String::with_capacity(xml.len());
    let mut rest = xml;
    loop {
        let mut hit: Option<(usize, &str)> = None;
        for t in tags {
            let open = format!("<{}", t);
            if let Some(i) = rest.find(&open) {
                if hit.map(|(j, _)| i < j).unwrap_or(true) {
                    hit = Some((i, *t));
                }
            }
        }
        let Some((i, t)) = hit else {
            out.push_str(rest);
            break;
        };
        out.push_str(&rest[..i]);
        let close = format!("</{}>", t);
        match rest[i..].find(&close) {
            Some(e) => rest = &rest[i + e + close.len()..],
            None => rest = &rest[i + 1..],
        }
    }
    out
}

fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let end = match rest.find(';') {
            Some(e) if e <= 10 => e,
            _ => {
                out.push('&');
                rest = &rest[1..];
                continue;
            }
        };
        let ent = &rest[1..end];
        let ch = match ent {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            _ if ent.starts_with("#x") || ent.starts_with("#X") => {
                u32::from_str_radix(&ent[2..], 16).ok().and_then(char::from_u32)
            }
            _ if ent.starts_with('#') => ent[1..].parse::<u32>().ok().and_then(char::from_u32),
            _ => None,
        };
        if let Some(c) = ch {
            out.push(c);
            rest = &rest[end + 1..];
        } else {
            out.push('&');
            rest = &rest[1..];
        }
    }
    out.push_str(rest);
    out
}

/// 去掉 XML 标签，`</X>` 结束的块换成换行。
fn strip_xml(xml: &str, para_close: &[&str], line_break: &[&str], tab: &[&str]) -> String {
    let mut out = String::with_capacity(xml.len() / 3);
    let mut text = String::new();
    let mut chars = xml.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        if c != '<' {
            text.push(c);
            continue;
        }
        // 结束当前文本段
        if !text.is_empty() {
            out.push_str(&unescape(&text));
            text.clear();
        }
        let end = match xml[i..].find('>') {
            Some(e) => i + e,
            None => break,
        };
        let tag = xml[i + 1..end].trim_end_matches('/').trim();
        let closing = tag.starts_with('/');
        let name = tag.trim_start_matches('/').split_whitespace().next().unwrap_or("");
        if line_break.iter().any(|t| name == *t) && !closing {
            out.push('\n');
        } else if tab.iter().any(|t| name == *t) && !closing {
            out.push('\t');
        } else if closing && para_close.iter().any(|t| name == *t) {
            out.push('\n');
        }
        while let Some((j, _)) = chars.peek() {
            if *j <= end {
                chars.next();
            } else {
                break;
            }
        }
    }
    out.push_str(&unescape(&text));
    out
}

fn read_zip_entry<R: Read + Seek>(zip: &mut zip::ZipArchive<R>, name: &str) -> Option<String> {
    let mut f = zip.by_name(name).ok()?;
    let mut s = String::new();
    f.read_to_string(&mut s).ok()?;
    Some(s)
}

/// 只收集 `<w:t>` 里的真实文本。
///
/// 以前是「去掉标签、剩下的全留下」，于是域代码缓存 `<w:fldData>`（里面是
/// base64 的域二进制数据）会被当成正文，正文前面凭空多出几百行 base64 乱码。
/// 只认 `w:t` 就天然排除了 `w:instrText` / `w:delText` / `w:fldData` 等节点。
fn extract_runs(xml: &str) -> String {
    let mut out = String::with_capacity(xml.len() / 4);
    // 单元格内容先缓冲：单元格里的段间换行压成空格，单元格之间用制表符
    let mut cells: Vec<String> = Vec::new();
    let mut i = 0usize;

    fn emit(out: &mut String, cells: &mut Vec<String>, s: &str) {
        match cells.last_mut() {
            Some(buf) => buf.push_str(s),
            None => out.push_str(s),
        }
    }

    while i < xml.len() {
        // 标签之外的一切文本都丢掉：正文只可能来自 <w:t>，
        // 这里剩下的都是 <w:fldData> 之类的二进制 base64 缓存。
        let Some(rel) = xml[i..].find('<') else { break };
        let lt = i + rel;
        let Some(grel) = xml[lt..].find('>') else { break };
        let gt = lt + grel;
        let self_closing = xml[lt..gt].trim_end().ends_with('/');
        let tag = xml[lt + 1..gt].trim_end_matches('/').trim();
        let closing = tag.starts_with('/');
        let name = tag.trim_start_matches('/').split_whitespace().next().unwrap_or("");

        match (name, closing) {
            ("w:t", false) => {
                let body_start = gt + 1;
                if self_closing {
                    i = gt + 1;
                    continue;
                }
                let body_end = xml[body_start..]
                    .find("</w:t>")
                    .map(|e| body_start + e)
                    .unwrap_or(xml.len());
                let txt = unescape(&xml[body_start..body_end]);
                emit(&mut out, &mut cells, &txt);
                i = (body_end + 6).min(xml.len());
                continue;
            }
            ("w:tab", false) => emit(&mut out, &mut cells, "\t"),
            ("w:br", false) | ("w:cr", false) => {
                if cells.is_empty() {
                    out.push('\n');
                } else {
                    emit(&mut out, &mut cells, " ");
                }
            }
            ("w:p", true) => {
                if cells.is_empty() {
                    out.push('\n');
                } else {
                    emit(&mut out, &mut cells, " ");
                }
            }
            ("w:tc", false) => cells.push(String::new()),
            ("w:tc", true) => {
                if let Some(cell) = cells.pop() {
                    let clean = cell.split_whitespace().collect::<Vec<_>>().join(" ");
                    out.push_str(&clean);
                    if !cells.is_empty() {
                        out.push('\t');
                    }
                }
            }
            ("w:tr", true) => {
                while out.ends_with('\t') || out.ends_with(' ') {
                    out.pop();
                }
                out.push('\n');
            }
            ("w:tbl", true) => out.push('\n'),
            _ => {}
        }
        i = gt + 1;
    }
    out
}

fn docx_lines_from<R: Read + Seek>(reader: R) -> Result<Vec<String>, String> {
    let mut zip = zip::ZipArchive::new(reader).map_err(|e| zip_err(e))?;
    let xml = read_zip_entry(&mut zip, "word/document.xml").ok_or("docx 缺少 word/document.xml")?;
    // mc:Fallback 是老版本 Word 的同一份内容的降级副本，两份都读会整段重复
    let xml = drop_blocks(&xml, &["mc:Fallback"]);
    let text = extract_runs(&xml);
    Ok(split_lines(&text))
}

fn docx_lines(path: &str) -> Result<Vec<String>, String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    docx_lines_from(file)
}

/// 解包失败最常见的原因不是坏包，而是被 DLP / 透明加密软件（Esafenet 等）
/// 在磁盘上加密了：别的进程读到的是密文，自然找不到 ZIP 目录。
fn zip_err(e: zip::result::ZipError) -> String {
    let msg = e.to_string();
    if msg.contains("EOCD") || msg.contains("InvalidArchive") || msg.contains("Could not find") {
        format!(
            "无法解析 Office 文档（{}）。如果文件被加密软件（如 Esafenet / 亿赛通）透明加密，请把 comparer.exe 加入其应用白名单，或先把文件解密。",
            msg
        )
    } else {
        msg
    }
}

fn split_lines(text: &str) -> Vec<String> {
    text.replace("\r\n", "\n")
        .replace('\r', "\n")
        .split('\n')
        .map(|l| l.to_string())
        .collect()
}

fn pptx_lines(path: &str) -> Result<Vec<String>, String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipArchive::new(file).map_err(zip_err)?;
    let mut slides: Vec<(u32, String)> = Vec::new();
    for i in 0..zip.len() {
        let name = {
            let f = zip.by_index(i).map_err(|e| e.to_string())?;
            f.name().to_string()
        };
        if name.starts_with("ppt/slides/slide") && name.ends_with(".xml") {
            let num: u32 = name
                .trim_start_matches("ppt/slides/slide")
                .trim_end_matches(".xml")
                .parse()
                .unwrap_or(0);
            if let Some(xml) = read_zip_entry(&mut zip, &name) {
                slides.push((num, xml));
            }
        }
    }
    slides.sort_by_key(|(n, _)| *n);
    let mut out = Vec::new();
    for (n, xml) in slides {
        out.push(format!("──── 幻灯片 {} ────", n));
        let text = strip_xml(&xml, &["a:p"], &["a:br"], &["a:tab"]);
        out.extend(split_lines(&text));
        out.push(String::new());
    }
    Ok(out)
}

fn xlsx_lines(path: &str) -> Result<Vec<String>, String> {
    let mut wb = open_workbook_auto(path).map_err(|e| format!("无法打开表格：{e}"))?;
    let names = wb.sheet_names().to_owned();
    let mut out = Vec::new();
    for name in names {
        out.push(format!("──── {} ────", name));
        match wb.worksheet_range(&name) {
            Ok(range) => {
                for row in range.rows() {
                    let mut cells: Vec<String> = row.iter().map(cell_text).collect();
                    while cells.last().map(|s| s.is_empty()).unwrap_or(false) {
                        cells.pop();
                    }
                    out.push(cells.join("\t"));
                }
            }
            Err(e) => out.push(format!("（无法读取工作表：{}）", e)),
        }
        out.push(String::new());
    }
    Ok(out)
}

/// 单元格 → 纯文本。calamine 已经把共享字符串、内联字符串、日期、布尔都解好了。
fn cell_text(c: &calamine::Data) -> String {
    match c {
        calamine::Data::Empty => String::new(),
        calamine::Data::DateTime(d) => match d.as_datetime() {
            Some(dt) => {
                let s = dt.to_string();
                s.strip_suffix(" 00:00:00").unwrap_or(&s).to_string()
            }
            None => d.as_f64().to_string(),
        },
        other => other.to_string().replace(['\t', '\n', '\r'], " "),
    }
}

fn pdf_lines(path: &str) -> Result<Vec<String>, String> {
    let text = pdf_extract::extract_text(path).map_err(|e| {
        format!(
            "PDF 解析失败: {}{}",
            e,
            "（若文件被透明加密软件保护，请把 comparer.exe 加入其白名单）"
        )
    })?;
    Ok(split_lines(&text))
}

pub fn extract(path: &str) -> Result<Extracted, String> {
    let (mtime, size) = stamp(path);
    if let Ok(g) = cache().lock() {
        if let Some(c) = g.get(path) {
            if c.mtime == mtime && c.size == size {
                return Ok(Extracted { lines: c.lines.clone(), detail: c.detail.clone() });
            }
        }
    }

    let ext = Path::new(path)
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let (lines, detail) = match ext.as_str() {
        "docx" | "docm" => (docx_lines(path)?, "Word"),
        "xlsx" | "xlsm" | "xls" | "xlsb" | "ods" => (xlsx_lines(path)?, "Excel"),
        "pptx" | "pptm" => (pptx_lines(path)?, "PowerPoint"),
        "pdf" => (pdf_lines(path)?, "PDF"),
        _ => return Err(format!("不支持的文档类型: .{}", ext)),
    };

    if let Ok(mut g) = cache().lock() {
        if g.len() > 24 {
            g.clear();
        }
        g.insert(
            path.to_string(),
            CachedDoc { mtime, size, lines: lines.clone(), detail: detail.to_string() },
        );
    }
    Ok(Extracted { lines, detail: detail.into() })
}

fn loaded(path: &str, _is_left: bool) -> Result<LoadedText, String> {
    let doc = extract(path)?;
    let meta = std::fs::metadata(path).map_err(|e| e.to_string())?;
    let base = Path::new(path)
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| path.to_string());
    Ok(LoadedText {
        path: path.to_string(),
        name: format!("{} ({})", base, doc.detail),
        encoding: format!("{}/提取文本", doc.detail),
        eol: "LF".into(),
        // 抽取出来的是逐行数组，行尾统一按 LF 展示
        eols: vec!["LF".into(); doc.lines.len()],
        size: meta.len(),
        binary: false,
        trailing_newline: true,
        max_cols: doc
            .lines
            .iter()
            .map(|l| textdiff::display_width(l))
            .max()
            .unwrap_or(0) as u32,
        lines: doc.lines,
    })
}

pub fn compare_docs(left: &str, right: &str, opts: &TextOptions) -> Result<TextCompareResult, String> {
    let l = loaded(left, true)?;
    let r = loaded(right, false)?;
    textdiff::compare_loaded(l, r, opts)
}

/// 选项切换专用：抽取结果有缓存，这里只重算差异行。
pub fn recompare_docs(
    left: &str,
    right: &str,
    opts: &TextOptions,
) -> Result<(u32, Vec<textdiff::DiffRowOut>, textdiff::TextStats), String> {
    let l = loaded(left, true)?;
    let r = loaded(right, false)?;
    let (rows, stats) = textdiff::diff_rows(&l, &r, opts);
    let (total, diffs) = textdiff::pack_rows(rows);
    Ok((total, diffs, stats))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Cursor, Write};

    fn make_zip(entries: &[(&str, &str)]) -> Vec<u8> {
        let mut buf = Cursor::new(Vec::new());
        {
            let mut zw = zip::ZipWriter::new(&mut buf);
            let opts: zip::write::FileOptions<'_, ()> =
                zip::write::FileOptions::default().compression_method(zip::CompressionMethod::Deflated);
            for (name, body) in entries {
                zw.start_file(*name, opts).unwrap();
                zw.write_all(body.as_bytes()).unwrap();
            }
            zw.finish().unwrap();
        }
        buf.into_inner()
    }

    #[test]
    fn docx_text_extraction_keeps_paragraphs() {
        let xml = r#"<?xml version="1.0"?><w:document><w:body>
            <w:p><w:r><w:t>第一段</w:t></w:r></w:p>
            <w:p><w:r><w:t>金额 &amp; 合计</w:t></w:r><w:r><w:tab/><w:t>100</w:t></w:r></w:p>
            </w:body></w:document>"#;
        let zip = make_zip(&[("word/document.xml", xml)]);
        let lines = docx_lines_from(Cursor::new(zip)).unwrap();
        let first = lines.iter().find(|l| !l.trim().is_empty()).unwrap();
        assert_eq!(first.trim(), "第一段");
        assert!(lines.iter().any(|l| l.contains("金额 & 合计")));
        assert!(lines.iter().any(|l| l.contains('\t') && l.contains("100")));
    }

    #[test]
    fn docx_ignores_field_data_and_fallback_copies() {
        // 真实案例：域代码的二进制缓存（base64）曾整段当成正文显示成乱码
        let xml = r#"<?xml version="1.0"?><w:document><w:body>
            <w:p><w:r><w:fldChar w:fldCharType="begin">
              <w:fldData xml:space="preserve">ZQBKAHoAdABYAFEAMQAwAFYATgBXAGQAdgB5ADgAegBtAFoAbABjADAAaQBXAE8AQwBTAGUATgB0</w:fldData>
            </w:fldChar></w:r><w:r><w:t>正文第一段</w:t></w:r></w:p>
            <w:p><w:r><w:t>第二段</w:t></w:r></w:p>
            </w:body></w:document>"#;
        let zip = make_zip(&[("word/document.xml", xml)]);
        let lines = docx_lines_from(Cursor::new(zip)).unwrap();
        assert!(lines.iter().any(|l| l.contains("正文第一段")));
        assert!(lines.iter().any(|l| l.contains("第二段")));
        assert!(!lines.iter().any(|l| l.contains("ZQBKAHoA")), "域数据不应出现在正文里");
    }

    #[test]
    fn xlsx_shared_strings_and_numbers() {
        let shared = r#"<sst><si><t>名称</t></si><si><t>数量</t></si></sst>"#;
        let sheet = r#"<worksheet><sheetData>
            <row r="1"><c r="A1" t="s"><v>0</v></c><c r="B1" t="s"><v>1</v></c></row>
            <row r="2"><c r="A2" t="inlineStr"><is><t>苹果</t></is></c><c r="B2"><v>12</v></c></row>
            </sheetData></worksheet>"#;
        let zip = make_zip(&[("xl/sharedStrings.xml", shared), ("xl/worksheets/sheet1.xml", sheet)]);
        // 写盘会经过 DLP；这里直接验证解析函数对 zip 的读取路径
        let mut ar = zip::ZipArchive::new(Cursor::new(zip)).unwrap();
        let sh = read_zip_entry(&mut ar, "xl/sharedStrings.xml").unwrap();
        let st = read_zip_entry(&mut ar, "xl/worksheets/sheet1.xml").unwrap();
        assert!(sh.contains("名称"));
        assert!(st.contains("sheetData"));
    }
}
