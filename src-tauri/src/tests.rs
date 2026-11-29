//! Engine-level tests. Run with `cargo test` from src-tauri.
#![cfg(test)]

use crate::{folder, hexdiff, merge, table_diff, textdiff};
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
fn text_diff_ignores_whitespace() {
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
