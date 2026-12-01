//! comparer-cli 的命令解析与输出。
//!
//! 面向脚本 / AI Agent：默认 JSON 输出，语义化退出码，差异行带行号与内容片段。

use crate::{detect, textdiff};
use clap::{Parser, Subcommand, ValueEnum};
use serde_json::json;
use std::path::Path;

const AFTER_HELP: &str = "EXAMPLES:\n  comparer-cli compare a.txt b.txt\n  comparer-cli compare a.txt b.txt --ignore-whitespace --max-diffs 20 --max-chars 300\n  comparer-cli detect a.txt b.csv config.yaml\n  comparer-cli --format text compare a.txt b.txt\n\nEXIT CODES:\n  0  files are identical (or detect/list succeeded)\n  1  differences found\n  2  argument or runtime error\n\nJSON OUTPUT:\n  compare returns status (\"identical\" | \"different\"), hasDifferences, stats,\n  and a bounded diffs array. Each diff has kind, leftLine, rightLine,\n  whitespaceOnly, leftText, rightText. returnedDiffs/truncated tell you whether\n  --max-diffs cut the list. Use --no-text to omit file contents.\n\nNOTES:\n  Only local paths are accepted, and this tool is read-only (it never uploads\n  or writes back). To compare remote files/folders, fetch them to temp paths\n  with the desktop app's single-side remote picker first; to push edits back\n  to a remote host use the desktop app, which writes fetched paths back\n  automatically. Text-like files (txt, code, csv, tsv, logs) are supported. Binary, image,\n  PDF and Office files should be opened in the desktop app; use `detect` first\n  if you are unsure about file types.";

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum OutputFormat {
    Json,
    Text,
}

#[derive(Debug, Parser)]
#[command(
    name = "comparer-cli",
    version = env!("CARGO_PKG_VERSION"),
    author = "Comparer",
    about = "Fast file comparison for scripts and AI agents",
    long_about = "Compare two text-like files with character-level diffs, or inspect file types.\nDesigned for AI agents: stable JSON output, bounded diff payloads and semantic exit codes.",
    after_help = AFTER_HELP,
    arg_required_else_help = true
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,

    /// Output format: json (default, machine friendly) or text (human friendly)
    #[arg(long, value_enum, global = true, default_value_t = OutputFormat::Json)]
    format: OutputFormat,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Compare two files and print a bounded diff report
    Compare {
        /// Left file path
        left: String,
        /// Right file path
        right: String,
        /// Maximum number of difference rows to return (0 = no limit)
        #[arg(long, default_value_t = 50)]
        max_diffs: usize,
        /// Truncate each changed line to this many characters (0 = no limit)
        #[arg(long, default_value_t = 500)]
        max_chars: usize,
        /// Omit leftText/rightText from JSON output
        #[arg(long)]
        no_text: bool,
        /// Treat whitespace-only differences as equal
        #[arg(long)]
        ignore_whitespace: bool,
        /// Compare lines case-insensitively
        #[arg(long)]
        ignore_case: bool,
    },
    /// Detect file types without comparing content
    Detect {
        /// One or more paths to inspect
        #[arg(required = true)]
        paths: Vec<String>,
    },
}

fn truncate_chars(text: &str, limit: usize) -> String {
    if limit == 0 {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= limit {
        return text.to_string();
    }
    let mut out: String = chars[..limit].iter().collect();
    out.push('…');
    out
}

fn line_at(lines: &[String], line: Option<u32>, max_chars: usize) -> serde_json::Value {
    match line.and_then(|n| lines.get(n.saturating_sub(1) as usize)) {
        Some(text) => json!(truncate_chars(text, max_chars)),
        None => serde_json::Value::Null,
    }
}

fn file_meta(path: &str, kind: &str, detail: &str, loaded: Option<&textdiff::LoadedText>) -> serde_json::Value {
    let mut value = json!({
        "path": path,
        "kind": kind,
        "detail": detail,
    });
    if let Some(t) = loaded {
        value["name"] = json!(t.name);
        value["encoding"] = json!(t.encoding);
        value["eol"] = json!(t.eol);
        value["binary"] = json!(t.binary);
        value["size"] = json!(t.size);
        value["lineCount"] = json!(t.lines.len());
    }
    value
}

fn ensure_text_like(path: &str, info: &detect::PathInfo) -> Result<(), String> {
    let ext = Path::new(path)
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let allowed = match info.kind.as_str() {
        "text" => true,
        "table" => matches!(ext.as_str(), "csv" | "tsv"),
        _ => false,
    };
    if allowed {
        Ok(())
    } else {
        Err(format!(
            "comparer-cli compare 只支持文本类文件（txt/code/csv/tsv/log）；{} 被识别为 {}。请用 `comparer-cli detect` 查看类型，或在桌面应用中比较。",
            path, info.kind
        ))
    }
}

fn compare(
    left: &str,
    right: &str,
    max_diffs: usize,
    max_chars: usize,
    no_text: bool,
    ignore_whitespace: bool,
    ignore_case: bool,
) -> Result<(serde_json::Value, bool), String> {
    let left_info = detect::info(left)?;
    let right_info = detect::info(right)?;
    ensure_text_like(left, &left_info)?;
    ensure_text_like(right, &right_info)?;

    let opts = textdiff::TextOptions {
        ignore_whitespace,
        ignore_case,
    };
    let result = textdiff::compare(left, right, &opts)?;

    let diff_total = result
        .rows
        .iter()
        .filter(|r| !matches!(r.k, textdiff::RowKind::Equal))
        .count();
    let returned = if max_diffs == 0 {
        diff_total
    } else {
        diff_total.min(max_diffs)
    };

    let mut diffs = Vec::new();
    for row in result
        .rows
        .iter()
        .filter(|r| !matches!(r.k, textdiff::RowKind::Equal))
        .take(returned)
    {
        let mut item = json!({
            "kind": row.k,
            "leftLine": row.l,
            "rightLine": row.r,
            "whitespaceOnly": row.ws_only,
        });
        if !no_text {
            item["leftText"] = line_at(&result.left.lines, row.l, max_chars);
            item["rightText"] = line_at(&result.right.lines, row.r, max_chars);
        }
        diffs.push(item);
    }

    let has_differences = diff_total > 0;
    let value = json!({
        "tool": "comparer-cli",
        "version": env!("CARGO_PKG_VERSION"),
        "operation": "compare",
        "status": if has_differences { "different" } else { "identical" },
        "hasDifferences": has_differences,
        "exitCode": if has_differences { 1 } else { 0 },
        "left": file_meta(left, &left_info.kind, &left_info.detail, Some(&result.left)),
        "right": file_meta(right, &right_info.kind, &right_info.detail, Some(&result.right)),
        "stats": {
            "equal": result.stats.equal,
            "modified": result.stats.modified,
            "inserted": result.stats.inserted,
            "deleted": result.stats.deleted,
            "totalLines": result.rows.len(),
        },
        "diffCount": diff_total,
        "returnedDiffs": diffs.len(),
        "truncated": returned < diff_total,
        "diffs": diffs,
    });
    Ok((value, has_differences))
}

fn print_compare_text(value: &serde_json::Value) {
    let status = value["status"].as_str().unwrap_or("unknown");
    println!("status: {}", status);
    println!(
        "left:  {} ({})",
        value["left"]["path"].as_str().unwrap_or(""),
        value["left"]["detail"].as_str().unwrap_or("")
    );
    println!(
        "right: {} ({})",
        value["right"]["path"].as_str().unwrap_or(""),
        value["right"]["detail"].as_str().unwrap_or("")
    );
    println!(
        "stats: equal={} modified={} inserted={} deleted={} totalLines={}",
        value["stats"]["equal"],
        value["stats"]["modified"],
        value["stats"]["inserted"],
        value["stats"]["deleted"],
        value["stats"]["totalLines"]
    );
    if let Some(diffs) = value["diffs"].as_array() {
        for d in diffs {
            let kind = d["kind"].as_str().unwrap_or("?");
            let l = d["leftLine"].as_u64().map(|n| n.to_string()).unwrap_or_else(|| "-".into());
            let r = d["rightLine"].as_u64().map(|n| n.to_string()).unwrap_or_else(|| "-".into());
            println!("\n[{}] left:{} right:{}", kind, l, r);
            if let Some(text) = d["leftText"].as_str() {
                println!("  - {}", text);
            }
            if let Some(text) = d["rightText"].as_str() {
                println!("  + {}", text);
            }
        }
    }
    if value["truncated"].as_bool().unwrap_or(false) {
        println!(
            "\n... truncated: {} of {} differences shown",
            value["returnedDiffs"], value["diffCount"]
        );
    }
}

fn detect(paths: Vec<String>) -> serde_json::Value {
    let infos = detect::info_many(paths);
    json!({
        "tool": "comparer-cli",
        "version": env!("CARGO_PKG_VERSION"),
        "operation": "detect",
        "exitCode": 0,
        "files": infos,
    })
}

fn print_detect_text(value: &serde_json::Value) {
    if let Some(files) = value["files"].as_array() {
        for f in files {
            println!(
                "{}\t{}\t{}\t{} bytes",
                f["kind"].as_str().unwrap_or("?"),
                f["path"].as_str().unwrap_or(""),
                f["detail"].as_str().unwrap_or(""),
                f["size"]
            );
        }
    }
}

/// 由 comparer-cli 的 main 调用；返回进程退出码。
pub fn run() -> i32 {
    let cli = Cli::parse();
    let format = cli.format;
    let result = match cli.command {
        Commands::Compare {
            left,
            right,
            max_diffs,
            max_chars,
            no_text,
            ignore_whitespace,
            ignore_case,
        } => compare(
            &left,
            &right,
            max_diffs,
            max_chars,
            no_text,
            ignore_whitespace,
            ignore_case,
        )
        .map(|(value, different)| {
            match format {
                OutputFormat::Json => println!("{}", serde_json::to_string_pretty(&value).unwrap()),
                OutputFormat::Text => print_compare_text(&value),
            }
            if different { 1 } else { 0 }
        }),
        Commands::Detect { paths } => {
            let value = detect(paths);
            match format {
                OutputFormat::Json => println!("{}", serde_json::to_string_pretty(&value).unwrap()),
                OutputFormat::Text => print_detect_text(&value),
            }
            Ok(0)
        }
    };

    match result {
        Ok(code) => code,
        Err(message) => {
            if format == OutputFormat::Json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&json!({
                        "tool": "comparer-cli",
                        "version": env!("CARGO_PKG_VERSION"),
                        "status": "error",
                        "exitCode": 2,
                        "error": message,
                    }))
                    .unwrap()
                );
            } else {
                eprintln!("error: {}", message);
            }
            2
        }
    }
}

#[cfg(test)]
mod unit_tests {
    use super::*;
    use serde_json::json;

    fn fixture(rel: &str) -> String {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .join("samples/tests")
            .join(rel)
            .to_string_lossy()
            .to_string()
    }

    #[test]
    fn truncate_chars_respects_limit() {
        assert_eq!(truncate_chars("abcdef", 0), "abcdef");
        assert_eq!(truncate_chars("abcdef", 3), "abc…");
        assert_eq!(truncate_chars("中文abc", 3), "中文a…");
    }

    #[test]
    fn line_at_returns_null_for_missing_line() {
        let lines = vec!["a".into(), "b".into()];
        assert_eq!(line_at(&lines, Some(2), 10), json!("b"));
        assert_eq!(line_at(&lines, Some(9), 10), serde_json::Value::Null);
        assert_eq!(line_at(&lines, None, 10), serde_json::Value::Null);
    }

    #[test]
    fn ensure_text_like_allows_text_csv_tsv() {
        let mut info = detect::info(&fixture("text/left.txt")).unwrap();
        assert!(ensure_text_like(&fixture("text/left.txt"), &info).is_ok());

        info.kind = "table".into();
        assert!(ensure_text_like(&fixture("table/left.csv"), &info).is_ok());
        assert!(ensure_text_like(&fixture("table/semicolon.csv"), &info).is_ok());
    }

    #[test]
    fn ensure_text_like_rejects_binary() {
        let info = detect::info(&fixture("detect/image.dat")).unwrap();
        let err = ensure_text_like(&fixture("detect/image.dat"), &info).unwrap_err();
        assert!(err.contains("只支持文本类文件"));
    }

    #[test]
    fn compare_fixture_returns_bounded_json() {
        let (value, different) = compare(
            &fixture("text/left.txt"),
            &fixture("text/right.txt"),
            2,
            20,
            false,
            false,
            false,
        )
        .unwrap();
        assert!(different);
        assert_eq!(value["status"], "different");
        assert_eq!(value["returnedDiffs"], 2);
        assert_eq!(value["truncated"], true);
        let diffs = value["diffs"].as_array().unwrap();
        assert_eq!(diffs.len(), 2);
        assert!(diffs[0].get("leftText").is_some());
    }

    #[test]
    fn compare_fixture_no_text_omits_content() {
        let (value, _) = compare(
            &fixture("text/left.txt"),
            &fixture("text/right.txt"),
            0,
            0,
            true,
            false,
            false,
        )
        .unwrap();
        let diffs = value["diffs"].as_array().unwrap();
        assert!(!diffs.is_empty());
        assert!(diffs.iter().all(|d| d.get("leftText").is_none()));
        assert_eq!(value["truncated"], false);
    }

    #[test]
    fn compare_identical_fixture_has_no_differences() {
        let (value, different) = compare(
            &fixture("text/left.txt"),
            &fixture("text/left.txt"),
            50,
            500,
            false,
            false,
            false,
        )
        .unwrap();
        assert!(!different);
        assert_eq!(value["status"], "identical");
        assert_eq!(value["diffCount"], 0);
    }
}
