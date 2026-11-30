//! Engine-level tests. Run with `cargo test` from src-tauri.
#![cfg(test)]

use crate::{detect, folder, hexdiff, imgdiff, merge, table_diff, textdiff};
use std::path::PathBuf;

#[test]
fn split_lines_tracks_each_eol_kind() {
    // CRLF 与 LF 混用：逐行记住是哪一种
    let (lines, eols) = textdiff::split_lines_with_eol("a\r\nb\nc");
    assert_eq!(lines, vec!["a", "b", "c"]);
    assert_eq!(eols, vec!["CRLF", "LF", ""]);

    let (lines, eols) = textdiff::split_lines_with_eol("x\n");
    assert_eq!(lines, vec!["x"]);
    assert_eq!(eols, vec!["LF"]);

    // 回归：LF 文件里夹一个孤立 \r，那是行内容，不是换行符。
    // 早期把它当换行切会让「只差一个 \r 的两个日志」被误判为完全相同。
    let (lines, eols) = textdiff::split_lines_with_eol("a\nb\rc\nd");
    assert_eq!(lines, vec!["a", "b\rc", "d"]);
    assert_eq!(eols, vec!["LF", "LF", ""]);

    // 只有 CR 的老式 Mac 文本才按 \r 切行
    let (lines, eols) = textdiff::split_lines_with_eol("a\rb\rc");
    assert_eq!(lines, vec!["a", "b", "c"]);
    assert_eq!(eols, vec!["CR", "CR", ""]);
}

fn sample(rel: &str) -> String {
    let base = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join("samples");
    base.join(rel).to_string_lossy().to_string()
}

#[test]
fn text_diff_detects_changes() {
    let opts = textdiff::TextOptions::default();
    let res = textdiff::compare(&sample("files/left.rs"), &sample("files/right.rs"), &opts).unwrap();

    assert!(res.stats.modified > 0, "expected modified lines");
    assert!(res.stats.inserted > 0, "expected inserted lines");
    assert!(res.left.eol == "LF" || res.left.eol == "CRLF");
    assert_eq!(res.left.encoding, "UTF-8");

    // Rows must be contiguous and every row must reference at least one side.
    for row in &res.rows {
        assert!(row.l.is_some() || row.r.is_some());
    }
    let replaced = res.rows.iter().find(|r| matches!(r.k, textdiff::RowKind::Replace) && !r.ls.is_empty());
    assert!(replaced.is_some(), "expected inline spans on a replaced line");

    let total = res.stats.equal + res.stats.modified + res.stats.inserted + res.stats.deleted;
    assert_eq!(total as usize, res.rows.len());
}

#[test]
fn text_compare_missing_file_returns_error() {
    let strict = textdiff::compare(
        &sample("files/left.cs"),
        &sample("files/right.cs"),
        &textdiff::TextOptions::default(),
    );
    assert!(strict.is_err(), "missing files should error, not panic");
}

#[test]
fn text_identical_file_has_no_diff() {
    let opts = textdiff::TextOptions::default();
    let path = sample("left/src/main.rs");
    let res = textdiff::compare(&path, &path, &opts).unwrap();
    assert_eq!(res.stats.modified, 0);
    assert_eq!(res.stats.inserted, 0);
    assert_eq!(res.stats.deleted, 0);
    assert!(res.rows.iter().all(|r| matches!(r.k, textdiff::RowKind::Equal)));
}

#[test]
fn folder_compare_classifies_entries() {
    let opts = folder::FolderOptions::default();
    let res = folder::compare(&sample("left"), &sample("right"), &opts).unwrap();

    let status = |rel: &str| {
        res.entries
            .iter()
            .find(|e| e.rel == rel)
            .map(|e| e.status.clone())
            .unwrap_or_default()
    };

    assert_eq!(status("only-left.txt"), "leftOnly");
    assert_eq!(status("only-right.txt"), "rightOnly");
    assert_eq!(status("extra/note.txt"), "rightOnly");
    assert_eq!(status("same.txt"), "same");
    assert_eq!(status("docs/readme.md"), "differ");
    // parent folder picks up the child difference
    assert_eq!(status("docs"), "differ");
    // identical file must stay "same"
    assert_eq!(status("src/main.rs"), "same");

    assert_eq!(res.stats.left_only, 1);
    // "extra" folder itself plus its single child
    assert!(res.stats.right_only >= 2);
    assert!(res.stats.same >= 2);
}

#[test]
fn folder_content_hash_mode() {
    let opts = folder::FolderOptions {
        compare_mode: "content".into(),
        ..Default::default()
    };
    let res = folder::compare(&sample("left"), &sample("right"), &opts).unwrap();
    let same = res.entries.iter().find(|e| e.rel == "same.txt").unwrap();
    assert_eq!(same.status, "same");
    let differ = res.entries.iter().find(|e| e.rel == "docs/readme.md").unwrap();
    assert_eq!(differ.status, "differ");
}

#[test]
fn folder_filter_excludes_paths() {
    let opts = folder::FolderOptions {
        filters: vec!["extra".into(), "*.bin".into()],
        ..Default::default()
    };
    let res = folder::compare(&sample("left"), &sample("right"), &opts).unwrap();
    assert!(!res.entries.iter().any(|e| e.rel.starts_with("extra")));
    assert!(!res.entries.iter().any(|e| e.rel.ends_with(".bin")));
}

#[test]
fn table_compare_reports_cells() {
    let res = table_diff::compare(&sample("files/left.csv"), &sample("files/right.csv"), &Default::default()).unwrap();
    assert_eq!(res.cols, 4);
    assert_eq!(res.left_rows.len(), 5);
    assert_eq!(res.right_rows.len(), 6);
    assert!(res.modified > 0);
    assert!(res.inserted > 0);
    let changed = res.rows.iter().find(|r| !r.cells.is_empty()).unwrap();
    assert!(!changed.cells.is_empty());
}

#[test]
fn hex_stats_counts_differing_bytes() {
    let s = hexdiff::stats(&sample("left/data.bin"), &sample("right/data.bin"));
    assert_eq!(s.left_size, 400);
    assert_eq!(s.right_size, 420);
    assert!(s.differing_bytes >= 20);
    assert!(s.first_diff.is_some());
}

#[test]
fn hex_page_reads_window() {
    let page = hexdiff::page(&hexdiff::HexRequest {
        left: sample("left/data.bin"),
        right: sample("right/data.bin"),
        offset: 0,
        len: 16,
    });
    assert_eq!(page.left.len(), 16);
    assert_eq!(page.right.len(), 16);
    assert_eq!(page.left_size, 400);
}

#[test]
fn merge_three_way_classifies_rows() {
    let dir = std::env::temp_dir().join("comparer-merge-test");
    std::fs::create_dir_all(&dir).unwrap();
    let base = dir.join("base.txt");
    let l = dir.join("left.txt");
    let r = dir.join("right.txt");
    std::fs::write(&base, "a\nb\nc\nd\n").unwrap();
    std::fs::write(&l, "a\nB-left\nc\nd\n").unwrap();
    std::fs::write(&r, "a\nb\nc\nD-right\n").unwrap();

    let res = merge::compare(&merge::MergeRequest {
        left: l.to_string_lossy().to_string(),
        center: base.to_string_lossy().to_string(),
        right: r.to_string_lossy().to_string(),
        ignore_whitespace: false,
        ignore_case: false,
    })
    .unwrap();

    assert_eq!(res.left_changes, 1);
    assert_eq!(res.right_changes, 1);
    assert_eq!(res.conflicts, 0);
    assert!(res
        .rows
        .iter()
        .any(|row| row.k == "leftChanged" && row.l.as_deref() == Some("B-left")));
    assert!(res
        .rows
        .iter()
        .any(|row| row.k == "rightChanged" && row.r.as_deref() == Some("D-right")));
}

#[test]
fn merge_detects_conflicts() {
    let dir = std::env::temp_dir().join("comparer-merge-conflict");
    std::fs::create_dir_all(&dir).unwrap();
    let base = dir.join("base.txt");
    let l = dir.join("left.txt");
    let r = dir.join("right.txt");
    std::fs::write(&base, "x\ny\n").unwrap();
    std::fs::write(&l, "x\nLEFT\n").unwrap();
    std::fs::write(&r, "x\nRIGHT\n").unwrap();

    let res = merge::compare(&merge::MergeRequest {
        left: l.to_string_lossy().to_string(),
        center: base.to_string_lossy().to_string(),
        right: r.to_string_lossy().to_string(),
        ignore_whitespace: false,
        ignore_case: false,
    })
    .unwrap();

    assert_eq!(res.conflicts, 1);
    assert!(res.rows.iter().any(|row| row.k == "conflict"));
}

#[test]
fn gbk_encoded_file_is_decoded() {
    let dir = std::env::temp_dir().join("comparer-gbk-test");
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join("gbk.txt");
    let (encoded, _, _) = encoding_rs::GBK.encode("中文测试\n第二行\n");
    std::fs::write(&p, encoded).unwrap();

    let loaded = textdiff::load(&p.to_string_lossy()).unwrap();
    assert_eq!(loaded.lines[0], "中文测试");
    assert!(loaded.encoding.starts_with("GBK") || loaded.encoding.starts_with("gbk"));
}

/* ---------------- block sync (writes files) ---------------- */

fn sync_fixture(name: &str, left: &str, right: &str) -> (String, String) {
    let dir = std::env::temp_dir().join(format!("comparer-sync-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let l = dir.join("left.txt");
    let r = dir.join("right.txt");
    std::fs::write(&l, left.as_bytes()).unwrap();
    std::fs::write(&r, right.as_bytes()).unwrap();
    (l.to_string_lossy().to_string(), r.to_string_lossy().to_string())
}

#[test]
fn sync_replace_block_from_right() {
    let (l, r) = sync_fixture("replace", "a\nb\nc\n", "a\nB2\nc\n");
    let res = textdiff::sync_block(&textdiff::SyncRequest {
        left: l.clone(),
        right: r,
        target: "left".into(),
        row: 1,
        single: false,
        options: Default::default(),
    })
    .unwrap();

    assert_eq!(res.applied, 1);
    assert_eq!(std::fs::read_to_string(&l).unwrap(), "a\nB2\nc\n");
    // a backup of the original must exist
    assert!(res.backup.is_some());
    assert!(std::path::Path::new(res.backup.as_ref().unwrap()).exists());
}

#[test]
fn sync_insert_block_into_left() {
    let (l, r) = sync_fixture("insert", "a\nc\n", "a\nb\nc\n");
    textdiff::sync_block(&textdiff::SyncRequest {
        left: l.clone(),
        right: r,
        target: "left".into(),
        row: 1,
        single: false,
        options: Default::default(),
    })
    .unwrap();

    assert_eq!(std::fs::read_to_string(&l).unwrap(), "a\nb\nc\n");
}

#[test]
fn sync_preserves_crlf_and_missing_trailing_newline() {
    let (l, r) = sync_fixture("crlf", "a\r\nb", "a\r\nB2");
    textdiff::sync_block(&textdiff::SyncRequest {
        left: l.clone(),
        right: r,
        target: "left".into(),
        row: 1,
        single: false,
        options: Default::default(),
    })
    .unwrap();

    assert_eq!(std::fs::read_to_string(&l).unwrap(), "a\r\nB2");
}

#[test]
fn sync_preserves_gbk_encoding() {
    let dir = std::env::temp_dir().join("comparer-sync-gbk");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let l = dir.join("left.txt");
    let r = dir.join("right.txt");
    let (lb, _, _) = encoding_rs::GBK.encode("中文\n第二行\n");
    let (rb, _, _) = encoding_rs::GBK.encode("中文\n第二行改\n");
    std::fs::write(&l, lb).unwrap();
    std::fs::write(&r, rb).unwrap();

    textdiff::sync_block(&textdiff::SyncRequest {
        left: l.to_string_lossy().to_string(),
        right: r.to_string_lossy().to_string(),
        target: "left".into(),
        row: 1,
        single: false,
        options: Default::default(),
    })
    .unwrap();

    let bytes = std::fs::read(&l).unwrap();
    let (decoded, _, _) = encoding_rs::GBK.decode(&bytes);
    assert_eq!(decoded, "中文\n第二行改\n");
}

#[test]
fn sync_rejects_equal_row() {
    let (l, r) = sync_fixture("equal", "a\nb\n", "a\nc\n");
    let err = textdiff::sync_block(&textdiff::SyncRequest {
        left: l,
        right: r,
        target: "left".into(),
        row: 0,
        single: false,
        options: Default::default(),
    });
    assert!(err.is_err());
}

/* ---------------- 单行回写 ---------------- */

#[test]
fn sync_single_row_inside_block_only_touches_one_line() {
    let (l, r) = sync_fixture("single-row", "a\nb\nc\nd\n", "a\nB\nC\nD\nd\n");
    // 整个块是 1..4，只同步第 2 行（row 索引 1 = 第一处替换）
    let res = textdiff::sync_block(&textdiff::SyncRequest {
        left: l.clone(),
        right: r,
        target: "left".into(),
        row: 1,
        single: true,
        options: Default::default(),
    })
    .unwrap();

    assert_eq!(res.applied, 1);
    assert_eq!(std::fs::read_to_string(&l).unwrap(), "a\nB\nc\nd\n");
}

#[test]
fn sync_single_row_deletes_extra_line_on_target() {
    // 右侧多一行 x：把该行从右侧删掉
    let (l, r) = sync_fixture("single-del", "a\nb\n", "a\nx\nb\n");
    textdiff::sync_block(&textdiff::SyncRequest {
        left: l,
        right: r.clone(),
        target: "right".into(),
        row: 1,
        single: true,
        options: Default::default(),
    })
    .unwrap();

    assert_eq!(std::fs::read_to_string(&r).unwrap(), "a\nb\n");
}

#[test]
fn sync_single_row_inserts_missing_line_on_target() {
    // 左侧多一行 x：把该行插进右侧
    let (l, r) = sync_fixture("single-ins", "a\nx\nb\n", "a\nb\n");
    textdiff::sync_block(&textdiff::SyncRequest {
        left: l,
        right: r.clone(),
        target: "right".into(),
        row: 1,
        single: true,
        options: Default::default(),
    })
    .unwrap();

    assert_eq!(std::fs::read_to_string(&r).unwrap(), "a\nx\nb\n");
}

/* ---------------- 忽略选项真的生效 ---------------- */

#[test]
fn ignore_whitespace_and_case_change_the_result() {
    let dir = std::env::temp_dir().join("comparer-ignore");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let l = dir.join("l.txt");
    let r = dir.join("r.txt");
    std::fs::write(&l, "Alpha   Beta\n第二行 内容\n").unwrap();
    std::fs::write(&r, "alpha Beta\n第二行   内容\n").unwrap();

    let ls = l.to_string_lossy().to_string();
    let rs = r.to_string_lossy().to_string();

    let strict = textdiff::compare(&ls, &rs, &Default::default()).unwrap();
    let strict_diff = strict.rows.iter().filter(|r| !matches!(r.k, textdiff::RowKind::Equal)).count();
    assert_eq!(strict_diff, 2, "默认应有两行差异");
    assert!(strict.rows.iter().any(|r| r.ws_only), "纯空白差异应被标记");

    let opts = textdiff::TextOptions { ignore_whitespace: true, ignore_case: true };
    let loose = textdiff::compare(&ls, &rs, &opts).unwrap();
    assert_eq!(
        loose.rows.iter().filter(|r| !matches!(r.k, textdiff::RowKind::Equal)).count(),
        0,
        "同时忽略空白与大小写后应完全一致"
    );
}

#[test]
fn whitespace_only_row_gets_spans_and_flag() {
    let dir = std::env::temp_dir().join("comparer-ws");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let l = dir.join("l.txt");
    let r = dir.join("r.txt");
    std::fs::write(&l, "value = 1   \n").unwrap();
    std::fs::write(&r, "value = 1\n").unwrap();

    let res = textdiff::compare(
        &l.to_string_lossy(),
        &r.to_string_lossy(),
        &Default::default(),
    )
    .unwrap();
    let row = &res.rows[0];
    assert!(row.ws_only);
    assert!(!row.ls.is_empty(), "空白差异必须给出高亮区间");
}

#[test]
#[ignore]
fn bench_big_file() {
    use std::time::Instant;
    let l = "D:/tmp/dec/d1.dat";
    let r = "D:/tmp/dec/d2.dat";
    if !std::path::Path::new(l).exists() {
        return;
    }
    let t0 = Instant::now();
    let ll = textdiff::load(l).unwrap();
    let rr = textdiff::load(r).unwrap();
    println!("load: {:?} ({} / {} lines)", t0.elapsed(), ll.lines.len(), rr.lines.len());

    let t1 = Instant::now();
    let res = textdiff::compare_loaded(ll, rr, &Default::default()).unwrap();
    println!("diff: {:?} ({} rows)", t1.elapsed(), res.rows.len());

    let t2 = Instant::now();
    let json = serde_json::to_vec(&res).unwrap();
    println!("json: {:?} ({} KB)", t2.elapsed(), json.len() / 1024);
}

/* ---------------- 固定样例：文本加载与差异 ---------------- */

fn tsample(rel: &str) -> String {
    sample(&format!("tests/{rel}"))
}

fn unique_temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("comparer-unit-{}-{}", name, std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn text_fixture_detects_bom_and_crlf() {
    let loaded = textdiff::load(&tsample("text/bom-crlf.txt")).unwrap();
    assert_eq!(loaded.lines, vec!["中文", "第二行"]);
    assert_eq!(loaded.eols, vec!["CRLF", "CRLF"]);
    assert!(loaded.encoding.to_ascii_lowercase().contains("utf-8"));
    assert!(loaded.trailing_newline);
}

#[test]
fn text_fixture_empty_and_no_trailing_newline() {
    let empty = textdiff::load(&tsample("text/empty.txt")).unwrap();
    assert_eq!(empty.lines, vec![""]);
    assert!(!empty.trailing_newline);

    let short = textdiff::load(&tsample("text/no-trailing.txt")).unwrap();
    assert_eq!(short.lines, vec!["a", "b"]);
    assert!(!short.trailing_newline);
    assert_eq!(short.eols, vec!["LF", ""]);
}

#[test]
fn text_fixture_binary_is_flagged() {
    let loaded = textdiff::load(&sample("left/data.bin")).unwrap();
    assert!(loaded.binary);
}

#[test]
fn text_fixture_whitespace_only_has_inline_spans() {
    let res = textdiff::compare(
        &tsample("text/whitespace-left.txt"),
        &tsample("text/whitespace-right.txt"),
        &Default::default(),
    )
    .unwrap();
    let row = res.rows.iter().find(|r| !matches!(r.k, textdiff::RowKind::Equal)).unwrap();
    assert!(row.ws_only);
    assert!(!row.ls.is_empty() || !row.rs.is_empty());
}

#[test]
fn text_fixture_case_only_is_equal_when_ignored() {
    let opts = textdiff::TextOptions {
        ignore_case: true,
        ..Default::default()
    };
    let res = textdiff::compare(
        &tsample("text/case-left.txt"),
        &tsample("text/case-right.txt"),
        &opts,
    )
    .unwrap();
    assert_eq!(res.stats.modified, 0);
    assert!(res.rows.iter().all(|r| matches!(r.k, textdiff::RowKind::Equal)));
}

#[test]
fn text_fixture_reports_replace_and_insert() {
    let res = textdiff::compare(
        &tsample("text/left.txt"),
        &tsample("text/right.txt"),
        &Default::default(),
    )
    .unwrap();
    assert!(res.stats.modified >= 1);
    assert!(res.stats.inserted >= 1);
    assert!(res.rows.iter().any(|r| matches!(r.k, textdiff::RowKind::Replace)));
    assert!(res.rows.iter().any(|r| matches!(r.k, textdiff::RowKind::Insert)));
}

#[test]
fn text_save_lines_preserves_bom_and_eol() {
    let dir = unique_temp("save-lines");
    let p = dir.join("bom.txt");
    std::fs::write(&p, b"\xef\xbb\xbfone\r\ntwo\r\n").unwrap();
    let res = textdiff::save_lines(&textdiff::SaveRequest {
        path: p.to_string_lossy().to_string(),
        lines: vec!["ONE".into(), "two".into()],
    })
    .unwrap();
    let bytes = std::fs::read(&p).unwrap();
    assert!(bytes.starts_with(&[0xEF, 0xBB, 0xBF]));
    assert_eq!(String::from_utf8_lossy(&bytes[3..]), "ONE\r\ntwo\r\n");
    assert_eq!(res.eol, "CRLF");
    assert!(res.backup.is_some());
}

/* ---------------- 固定样例：表格 ---------------- */

#[test]
fn table_fixture_detects_semicolon_delimiter() {
    let res = table_diff::compare(
        &tsample("table/semicolon.csv"),
        &tsample("table/semicolon.csv"),
        &Default::default(),
    )
    .unwrap();
    assert_eq!(res.left_delimiter, "分号");
    assert_eq!(res.cols, 3);
    assert_eq!(res.modified, 0);
}

#[test]
fn table_fixture_explicit_delimiter_overrides_auto() {
    let res = table_diff::compare(
        &tsample("table/left.csv"),
        &tsample("table/left.csv"),
        &table_diff::TableOptions {
            delimiter: ";".into(),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(res.left_delimiter, "分号");
    // 逗号内容按分号解析后仍是一列，但不应报错
    assert_eq!(res.cols, 1);
}

#[test]
fn table_fixture_tsv_compares_cells() {
    let res = table_diff::compare(
        &tsample("table/left.tsv"),
        &tsample("table/right.tsv"),
        &Default::default(),
    )
    .unwrap();
    assert_eq!(res.left_delimiter, "TAB");
    assert!(res.modified > 0);
    assert!(res.rows.iter().any(|r| r.cells.contains(&1)));
}

/* ---------------- 固定样例：十六进制 ---------------- */

#[test]
fn hex_fixture_stats_first_diff_and_tail() {
    let s = hexdiff::stats(&tsample("hex/left.bin"), &tsample("hex/right.bin"));
    assert_eq!(s.left_size, 16);
    assert_eq!(s.right_size, 20);
    assert_eq!(s.first_diff, Some(3));
    assert_eq!(s.differing_bytes, 5); // offset 3 一处不同 + 16..20 尾部新增
}

#[test]
fn hex_fixture_same_files_have_no_diff() {
    let s = hexdiff::stats(&tsample("hex/left.bin"), &tsample("hex/same.bin"));
    assert_eq!(s.differing_bytes, 0);
    assert_eq!(s.first_diff, None);
    assert_eq!(hexdiff::next_diff(&tsample("hex/left.bin"), &tsample("hex/same.bin"), 0, 1), None);
}

#[test]
fn hex_fixture_page_beyond_eof_returns_available_bytes() {
    let page = hexdiff::page(&hexdiff::HexRequest {
        left: tsample("hex/left.bin"),
        right: tsample("hex/right.bin"),
        offset: 14,
        len: 16,
    });
    assert_eq!(page.left, vec![14, 15]);
    assert_eq!(page.right, vec![14, 15, 16, 17, 18, 19]);
    assert_eq!(page.left_size, 16);
    assert_eq!(page.right_size, 20);
}

#[test]
fn hex_fixture_next_diff_finds_first_change() {
    let at = hexdiff::next_diff(&tsample("hex/left.bin"), &tsample("hex/right.bin"), 0, 1);
    assert_eq!(at, Some(3));
}

/* ---------------- 固定样例：图片与类型检测 ---------------- */

#[test]
fn image_fixture_changed_and_identical() {
    let changed = imgdiff::diff(&sample("files/demo-a.png"), &sample("files/demo-b.png")).unwrap();
    assert!(changed.changed > 0);
    assert!(!changed.same_size);
    assert_eq!(changed.left_width, 128);
    assert_eq!(changed.right_width, 32);

    let same = imgdiff::diff(&sample("files/demo-a.png"), &sample("files/demo-a.png")).unwrap();
    assert_eq!(same.changed, 0);
}

#[test]
fn detection_uses_magic_bytes_not_extension() {
    let (kind, _) = detect::detect(&tsample("detect/image.dat"));
    assert_eq!(kind, "image");
    let (kind, _) = detect::detect(&tsample("detect/readme.txt"));
    assert_eq!(kind, "text");
    let (kind, _) = detect::detect(&sample("left"));
    assert_eq!(kind, "folder");
}

#[test]
fn detection_pair_kind_routes_view() {
    let img = detect::info(&tsample("detect/image.dat")).unwrap();
    let text = detect::info(&tsample("detect/readme.txt")).unwrap();
    assert_eq!(detect::pair_kind(&img, &img), "image");
    assert_eq!(detect::pair_kind(&text, &text), "text");
    assert_eq!(detect::pair_kind(&img, &text), "hex");
}

/* ---------------- 固定样例：目录过滤 ---------------- */

#[test]
fn folder_fixture_hidden_files_can_be_toggled() {
    let l = sample("tests/folder/left");
    let r = sample("tests/folder/right");

    let hidden_off = folder::compare(&l, &r, &folder::FolderOptions::default()).unwrap();
    assert!(!hidden_off.entries.iter().any(|e| e.rel.starts_with(".hidden")));

    let hidden_on = folder::compare(
        &l,
        &r,
        &folder::FolderOptions {
            show_hidden: true,
            ..Default::default()
        },
    )
    .unwrap();
    let hidden = hidden_on.entries.iter().find(|e| e.rel == ".hidden.txt").unwrap();
    assert_eq!(hidden.status, "differ");
}

#[test]
fn folder_fixture_ignore_case_names() {
    let l = sample("tests/folder/left");
    let r = sample("tests/folder/right");

    let strict = folder::compare(&l, &r, &folder::FolderOptions::default()).unwrap();
    assert!(strict.entries.iter().any(|e| e.rel == "Mixed.txt"));
    assert!(strict.entries.iter().any(|e| e.rel == "mixed.txt"));

    let loose = folder::compare(
        &l,
        &r,
        &folder::FolderOptions {
            ignore_case_names: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert!(loose.entries.iter().any(|e| e.rel.to_ascii_lowercase() == "mixed.txt"));
}
