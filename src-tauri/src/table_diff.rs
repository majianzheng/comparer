//! Tabular comparison: CSV / TSV 走分隔符解析，Excel 工作簿走 calamine 按工作表读取。
//! 两侧都对齐成 `Vec<Vec<String>>`，再按行对齐、标出真正变化的单元格。

use calamine::{open_workbook_auto, Reader};
use serde::{Deserialize, Serialize};
use similar::{capture_diff_slices, Algorithm, DiffOp};
use std::path::Path;

use crate::textdiff;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TableOptions {
    /// "auto" | "," | "\t" | ";" | "|"（仅 CSV/TSV 生效）
    pub delimiter: String,
    /// 左侧工作簿要比较的工作表（None/空 = 自动配对）
    pub left_sheet: Option<String>,
    pub right_sheet: Option<String>,
}

impl Default for TableOptions {
    fn default() -> Self {
        Self {
            delimiter: "auto".into(),
            left_sheet: None,
            right_sheet: None,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TableRow {
    pub l: Option<u32>,
    pub r: Option<u32>,
    pub k: String,
    /// column indexes whose content changed inside a replaced row
    pub cells: Vec<u32>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TableResult {
    pub left_rows: Vec<Vec<String>>,
    pub right_rows: Vec<Vec<String>>,
    pub rows: Vec<TableRow>,
    pub left_delimiter: String,
    pub right_delimiter: String,
    pub left_encoding: String,
    pub right_encoding: String,
    /// 左侧工作簿的全部工作表名（CSV 为空）
    pub left_sheets: Vec<String>,
    pub right_sheets: Vec<String>,
    /// 实际拿来比较的工作表名
    pub left_sheet: String,
    pub right_sheet: String,
    pub cols: u32,
    pub equal: u32,
    pub modified: u32,
    pub inserted: u32,
    pub deleted: u32,
}

const BOOK_EXT: &[&str] = &["xlsx", "xlsm", "xlsb", "xls", "ods"];

fn ext_of(path: &str) -> String {
    Path::new(path)
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default()
}

fn is_book(path: &str) -> bool {
    BOOK_EXT.contains(&ext_of(path).as_str())
}

struct Parsed {
    rows: Vec<Vec<String>>,
    sheets: Vec<String>,
    sheet: String,
    label: String,
    encoding: String,
}

/// 单元格 → 纯文本。calamine 已经把共享字符串、日期、布尔都解好了。
fn cell_text(c: &calamine::Data) -> String {
    match c {
        calamine::Data::Empty => String::new(),
        // 日期默认会显示成 45578 这种序列号，两侧都对但肉眼无法核对
        calamine::Data::DateTime(d) => match d.as_datetime() {
            Some(dt) => {
                let s = dt.to_string();
                s.strip_suffix(" 00:00:00").unwrap_or(&s).to_string()
            }
            None => d.as_f64().to_string(),
        },
        other => other.to_string().replace(['\t', '\n', '\r'], " ").trim().to_string(),
    }
}

fn read_sheet(path: &str, want: Option<&str>) -> Result<Parsed, String> {
    let mut wb = open_workbook_auto(path).map_err(|e| format!("无法打开工作簿：{e}"))?;
    let names: Vec<String> = wb.sheet_names().to_owned();
    if names.is_empty() {
        return Err("工作簿里没有工作表".into());
    }
    let pick = match want {
        Some(w) if !w.is_empty() && names.iter().any(|n| n == w) => w.to_string(),
        _ => names[0].clone(),
    };
    let range = wb
        .worksheet_range(&pick)
        .map_err(|e| format!("无法读取工作表「{}」：{e}", pick))?;
    let mut rows: Vec<Vec<String>> = Vec::new();
    for row in range.rows() {
        let mut cells: Vec<String> = row.iter().map(cell_text).collect();
        while cells.last().map(|s| s.is_empty()).unwrap_or(false) {
            cells.pop();
        }
        rows.push(cells);
    }
    while rows.last().map(|r| r.is_empty()).unwrap_or(false) {
        rows.pop();
    }
    Ok(Parsed {
        rows,
        sheets: names,
        sheet: pick,
        label: "Excel".into(),
        encoding: "Excel".into(),
    })
}

fn delimiter_name(b: u8) -> String {
    match b {
        b'\t' => "TAB".into(),
        b',' => "逗号".into(),
        b';' => "分号".into(),
        b'|' => "竖线".into(),
        other => (other as char).to_string(),
    }
}

fn detect_delimiter(text: &str) -> u8 {
    let candidates = [b',', b'\t', b';', b'|'];
    let sample: Vec<&str> = text.lines().take(8).collect();
    let mut best = (b',', 0usize);
    for c in candidates {
        let total: usize = sample.iter().map(|l| l.bytes().filter(|b| *b == c).count()).sum();
        if total > best.1 {
            best = (c, total);
        }
    }
    best.0
}

fn read_delimited(path: &str, forced: &str) -> Result<Parsed, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("读取失败：{e}"))?;
    let (text, encoding) = textdiff::decode(&bytes);
    let delim = if forced.is_empty() || forced == "auto" {
        detect_delimiter(&text)
    } else {
        forced.as_bytes().first().copied().unwrap_or(b',')
    };
    let mut rdr = csv::ReaderBuilder::new()
        .delimiter(delim)
        .has_headers(false)
        .flexible(true)
        .from_reader(text.as_bytes());
    let mut rows = Vec::new();
    for rec in rdr.records() {
        match rec {
            Ok(r) => rows.push(r.iter().map(|c| c.trim().to_string()).collect()),
            Err(_) => continue,
        }
    }
    Ok(Parsed {
        rows,
        sheets: Vec::new(),
        sheet: String::new(),
        label: delimiter_name(delim),
        encoding,
    })
}

fn read_side(path: &str, forced: &str, sheet: Option<&str>) -> Result<Parsed, String> {
    if is_book(path) {
        read_sheet(path, sheet)
    } else {
        read_delimited(path, forced)
    }
}

fn row_key(row: &[String]) -> String {
    row.join("\u{1f}")
}

pub fn compare(left: &str, right: &str, opts: &TableOptions) -> Result<TableResult, String> {
    // 一侧指定了工作表、另一侧也有同名表时自动配对，避免两边比了不同的表
    let mut lsheet = opts.left_sheet.clone().filter(|s| !s.is_empty());
    let mut rsheet = opts.right_sheet.clone().filter(|s| !s.is_empty());
    if lsheet.is_none() && rsheet.is_some() && is_book(left) && is_book(right) {
        lsheet = rsheet.clone();
    }
    if rsheet.is_none() && lsheet.is_some() && is_book(left) && is_book(right) {
        rsheet = lsheet.clone();
    }

    let lp = read_side(left, &opts.delimiter, lsheet.as_deref())?;
    let rp = read_side(right, &opts.delimiter, rsheet.as_deref())?;
    let lrows = lp.rows;
    let rrows = rp.rows;

    let lk: Vec<String> = lrows.iter().map(|r| row_key(r)).collect();
    let rk: Vec<String> = rrows.iter().map(|r| row_key(r)).collect();

    let mut rows: Vec<TableRow> = Vec::new();
    let mut equal = 0u32;
    let mut modified = 0u32;
    let mut inserted = 0u32;
    let mut deleted = 0u32;

    for op in capture_diff_slices(Algorithm::Myers, &lk, &rk) {
        match op {
            DiffOp::Equal {
                old_index,
                new_index,
                len,
            } => {
                for i in 0..len {
                    rows.push(TableRow {
                        l: Some((old_index + i) as u32),
                        r: Some((new_index + i) as u32),
                        k: "equal".into(),
                        cells: Vec::new(),
                    });
                }
                equal += len as u32;
            }
            DiffOp::Delete {
                old_index, old_len, ..
            } => {
                for i in 0..old_len {
                    rows.push(TableRow {
                        l: Some((old_index + i) as u32),
                        r: None,
                        k: "delete".into(),
                        cells: Vec::new(),
                    });
                }
                deleted += old_len as u32;
            }
            DiffOp::Insert {
                new_index, new_len, ..
            } => {
                for i in 0..new_len {
                    rows.push(TableRow {
                        l: None,
                        r: Some((new_index + i) as u32),
                        k: "insert".into(),
                        cells: Vec::new(),
                    });
                }
                inserted += new_len as u32;
            }
            DiffOp::Replace {
                old_index,
                old_len,
                new_index,
                new_len,
            } => {
                let pair = old_len.min(new_len);
                for i in 0..pair {
                    let a = &lrows[old_index + i];
                    let b = &rrows[new_index + i];
                    let mut cells = Vec::new();
                    let n = a.len().max(b.len());
                    for c in 0..n {
                        let av = a.get(c).map(|s| s.as_str()).unwrap_or("");
                        let bv = b.get(c).map(|s| s.as_str()).unwrap_or("");
                        if av != bv {
                            cells.push(c as u32);
                        }
                    }
                    rows.push(TableRow {
                        l: Some((old_index + i) as u32),
                        r: Some((new_index + i) as u32),
                        k: "replace".into(),
                        cells,
                    });
                    modified += 1;
                }
                for i in pair..old_len {
                    rows.push(TableRow {
                        l: Some((old_index + i) as u32),
                        r: None,
                        k: "delete".into(),
                        cells: Vec::new(),
                    });
                    deleted += 1;
                }
                for i in pair..new_len {
                    rows.push(TableRow {
                        l: None,
                        r: Some((new_index + i) as u32),
                        k: "insert".into(),
                        cells: Vec::new(),
                    });
                    inserted += 1;
                }
            }
        }
    }

    let cols = lrows
        .iter()
        .chain(rrows.iter())
        .map(|r| r.len())
        .max()
        .unwrap_or(0) as u32;

    Ok(TableResult {
        left_rows: lrows,
        right_rows: rrows,
        rows,
        left_delimiter: lp.label,
        right_delimiter: rp.label,
        left_encoding: lp.encoding,
        right_encoding: rp.encoding,
        left_sheets: lp.sheets,
        right_sheets: rp.sheets,
        left_sheet: lp.sheet,
        right_sheet: rp.sheet,
        cols,
        equal,
        modified,
        inserted,
        deleted,
    })
}
