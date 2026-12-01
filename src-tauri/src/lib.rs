pub mod cli;
mod detect;
mod doctext;
mod folder;
mod fsops;
mod hexdiff;
mod imgdiff;
mod ipc;
mod merge;
mod remote;
mod shellmenu;
mod table_diff;
mod textdiff;
mod webview2;

#[cfg(test)]
mod tests;

use serde::Serialize;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AppMeta {
    version: String,
    platform: String,
    arch: String,
    tauri: String,
}

/// 若本地路径是远程取回的临时文件，写回后上传远端；返回远端路径。
fn push_back_remote(local_path: &str) -> Result<Option<String>, String> {
    match remote::upload(local_path) {
        Ok(path) => Ok(path),
        Err(e) => Err(format!("本地已保存，但回写远端失败：{e}")),
    }
}

/// 从 FTP/SFTP 取回文件到临时目录（凭据不进命令行）
#[tauri::command]
async fn remote_fetch(req: remote::RemoteRequest) -> Result<remote::RemoteFile, String> {
    tauri::async_runtime::spawn_blocking(move || remote::fetch(&req))
        .await
        .map_err(|e| e.to_string())?
}

/// 列出远端目录（FTP/FTPS/SFTP），供远程文件选择器浏览。
#[tauri::command]
async fn remote_list(req: remote::RemoteRequest) -> Result<Vec<remote::RemoteEntry>, String> {
    tauri::async_runtime::spawn_blocking(move || remote::list(&req))
        .await
        .map_err(|e| e.to_string())?
}

/// 递归取回远端目录，返回本地临时目录用于文件夹比较。
#[tauri::command]
async fn remote_fetch_tree(req: remote::RemoteRequest) -> Result<remote::RemoteTreeResult, String> {
    tauri::async_runtime::spawn_blocking(move || remote::fetch_tree(&req))
        .await
        .map_err(|e| e.to_string())?
}

/// 查询本地路径是否对应一次远程取回（用于前端 REMOTE 标记）。
#[tauri::command]
fn is_remote_path(path: String) -> bool {
    remote::is_remote(&path)
}

#[tauri::command]
fn app_meta(app: tauri::AppHandle) -> AppMeta {
    let info = app.package_info();
    AppMeta {
        version: info.version.to_string(),
        platform: std::env::consts::OS.to_string(),
        arch: std::env::consts::ARCH.to_string(),
        tauri: tauri::VERSION.to_string(),
    }
}

#[tauri::command]
async fn compare_text(
    left: String,
    right: String,
    options: textdiff::TextOptions,
) -> Result<textdiff::CompactResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        textdiff::compare(&left, &right, &options).map(textdiff::compact)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn preview_text(path: String, max_lines: u32) -> Result<textdiff::LoadedText, String> {
    tauri::async_runtime::spawn_blocking(move || textdiff::preview(&path, max_lines as usize))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn compare_folders(
    left: String,
    right: String,
    options: folder::FolderOptions,
) -> Result<folder::FolderCompareResult, String> {
    tauri::async_runtime::spawn_blocking(move || folder::compare(&left, &right, &options))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn hex_read(req: hexdiff::HexRequest) -> Result<hexdiff::HexPage, String> {
    tauri::async_runtime::spawn_blocking(move || hexdiff::page(&req))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn hex_stats(left: String, right: String) -> Result<hexdiff::HexStats, String> {
    tauri::async_runtime::spawn_blocking(move || hexdiff::stats(&left, &right))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn hex_seek(left: String, right: String, from: u64, dir: i32) -> Result<Option<u64>, String> {
    tauri::async_runtime::spawn_blocking(move || hexdiff::next_diff(&left, &right, from, dir))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn compare_tables(
    left: String,
    right: String,
    options: table_diff::TableOptions,
) -> Result<table_diff::TableResult, String> {
    tauri::async_runtime::spawn_blocking(move || table_diff::compare(&left, &right, &options))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn compare_merge(req: merge::MergeRequest) -> Result<merge::MergeResult, String> {
    tauri::async_runtime::spawn_blocking(move || merge::compare(&req))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn sync_text_block(req: textdiff::SyncRequest) -> Result<textdiff::SyncResult, String> {
    let result = tauri::async_runtime::spawn_blocking(move || textdiff::sync_block(&req))
        .await
        .map_err(|e| e.to_string())??;

    // 若目标侧是远程取回的临时文件，同步后回写远端
    let remote = push_back_remote(&result.target)?;
    Ok(textdiff::SyncResult {
        remote,
        ..result
    })
}

#[tauri::command]
async fn save_text_lines(req: textdiff::SaveRequest) -> Result<textdiff::SaveResult, String> {
    let result = tauri::async_runtime::spawn_blocking(move || textdiff::save_lines(&req))
        .await
        .map_err(|e| e.to_string())??;

    // 保存后回写远端
    let remote = push_back_remote(&result.path)?;
    Ok(textdiff::SaveResult {
        remote,
        ..result
    })
}

#[tauri::command]
async fn image_diff(left: String, right: String) -> Result<imgdiff::ImageDiffResult, String> {
    tauri::async_runtime::spawn_blocking(move || imgdiff::diff(&left, &right))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn copy_path(from: String, to: String) -> Result<fsops::CopyReport, String> {
    let dst = to.clone();
    let result = tauri::async_runtime::spawn_blocking(move || fsops::copy(&from, &dst))
        .await
        .map_err(|e| e.to_string())??;

    // 若复制目标是远程取回的临时文件/目录，回写远端
    let remote = push_back_remote(&to)?;
    Ok(fsops::CopyReport {
        remote,
        ..result
    })
}

#[tauri::command]
async fn delete_path(path: String) -> Result<Option<String>, String> {
    let local = path.clone();
    tauri::async_runtime::spawn_blocking(move || fsops::delete(&local))
        .await
        .map_err(|e| e.to_string())??;

    // 删除后同步删除远端对应文件（若原本是远程取回）
    remote::delete_remote(&path)
}

#[tauri::command]
async fn write_text_file(path: String, content: String) -> Result<u64, String> {
    let local = path.clone();
    let bytes = tauri::async_runtime::spawn_blocking(move || fsops::write_text(&local, &content))
        .await
        .map_err(|e| e.to_string())??;

    // 写入后回写远端（合并视图中心可能是远程取回的临时文件）
    let _ = push_back_remote(&path)?;
    Ok(bytes)
}

#[tauri::command]
fn path_exists(path: String) -> bool {
    std::path::Path::new(&path).exists()
}

/* ---------------- 类型识别 / 多文件 / 文档 ---------------- */

#[tauri::command]
async fn detect_paths(paths: Vec<String>) -> Result<Vec<detect::PathInfo>, String> {
    tauri::async_runtime::spawn_blocking(move || detect::info_many(paths))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn detect_pair(left: String, right: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let l = detect::info(&left)?;
        let r = detect::info(&right)?;
        Ok(detect::pair_kind(&l, &r))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn compare_documents(
    left: String,
    right: String,
    options: textdiff::TextOptions,
) -> Result<textdiff::CompactResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        doctext::compare_docs(&left, &right, &options).map(textdiff::compact)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RowsResult {
    total: u32,
    diffs: Vec<textdiff::DiffRowOut>,
    stats: textdiff::TextStats,
}

/// 只重算差异行（前端已经持有两侧文本时用），避免每次切换选项都重传整份文件。
#[tauri::command]
async fn recompare(
    left: String,
    right: String,
    kind: String,
    options: textdiff::TextOptions,
) -> Result<RowsResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (total, diffs, stats) = if kind == "doc" {
            doctext::recompare_docs(&left, &right, &options)?
        } else {
            textdiff::recompare(&left, &right, &options)?
        };
        Ok::<RowsResult, String>(RowsResult { total, diffs, stats })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct MultiEntry {
    #[serde(flatten)]
    info: detect::PathInfo,
    same_as_base: bool,
}

/// 多文件视图：以第一个文件为基准，给出尺寸/内容是否一致。
#[tauri::command]
async fn quick_compare(paths: Vec<String>) -> Result<Vec<MultiEntry>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let infos = detect::info_many(paths);
        let base = infos.first().and_then(|i| if i.is_dir { None } else { Some(i.path.clone()) });
        let base_hash = base.as_deref().and_then(|p| fsops::hash_file(p).ok());
        infos
            .into_iter()
            .map(|info| {
                let same = match (&base_hash, info.is_dir) {
                    (Some(h), false) => fsops::hash_file(&info.path).map(|x| &x == h).unwrap_or(false),
                    _ => false,
                };
                MultiEntry { info, same_as_base: same }
            })
            .collect::<Vec<_>>()
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
fn paths_exist(paths: Vec<String>) -> Vec<bool> {
    paths
        .into_iter()
        .map(|p| std::path::Path::new(&p).exists())
        .collect()
}

/* ---------------- 右键菜单 / 单实例 ---------------- */

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ShellMenuStatus {
    registered: bool,
    current_exe: String,
    registered_exe: Option<String>,
}

fn current_exe_path() -> String {
    std::env::current_exe()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default()
}

#[cfg(windows)]
#[tauri::command]
fn shell_menu_status() -> ShellMenuStatus {
    ShellMenuStatus {
        registered: shellmenu::is_registered(),
        current_exe: current_exe_path(),
        registered_exe: shellmenu::registered_exe(),
    }
}

#[cfg(not(windows))]
#[tauri::command]
fn shell_menu_status() -> ShellMenuStatus {
    ShellMenuStatus {
        registered: false,
        current_exe: current_exe_path(),
        registered_exe: None,
    }
}

#[cfg(windows)]
#[tauri::command]
async fn shell_menu_set(enable: bool) -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(move || {
        if enable {
            let exe = current_exe_path();
            shellmenu::register(&exe)?;
        } else {
            shellmenu::unregister()?;
        }
        Ok(shellmenu::is_registered())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(not(windows))]
#[tauri::command]
async fn shell_menu_set(_enable: bool) -> Result<bool, String> {
    Err("资源管理器右键菜单仅 Windows 支持".into())
}

#[tauri::command]
fn take_cli_paths() -> Vec<String> {
    ipc::take_pending()
}

/// 解析命令行：`--compare a b`、`--compare a --compare b` 或裸路径都接受。
fn cli_paths() -> Vec<String> {
    let mut out = Vec::new();
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        if a == "--compare" || a == "-c" {
            if let Some(p) = args.next() {
                out.push(p);
            }
        } else if a.starts_with("--") {
            continue;
        } else {
            out.push(a);
        }
    }
    out
}

pub fn run() {
    // 诊断开关：把文档抽取结果直接打印出来，便于定位乱码/漏段
    // （debug 版有控制台；release 版是 windows 子系统，输出会被丢弃）
    let raw_args: Vec<String> = std::env::args().collect();
    if raw_args.get(1).map(|s| s.as_str()) == Some("--dump-text") {
        if let Some(p) = raw_args.get(2) {
            match doctext::extract(p) {
                Ok(e) => {
                    eprintln!("[dump] {} lines, detail={}", e.lines.len(), e.detail);
                    for (i, l) in e.lines.iter().enumerate() {
                        println!("{:>5}| {}", i + 1, l);
                    }
                }
                Err(err) => eprintln!("[dump] error: {}", err),
            }
        }
        return;
    }

    // 诊断开关：把工作簿的工作表/前几行打印出来，便于定位 Excel 读取问题
    if raw_args.get(1).map(|s| s.as_str()) == Some("--dump-table") {
        if let Some(p) = raw_args.get(2) {
            match table_diff::compare(p, p, &Default::default()) {
                Ok(r) => {
                    eprintln!(
                        "[table] sheets={:?} sheet={} rows={} cols={}",
                        r.left_sheets,
                        r.left_sheet,
                        r.left_rows.len(),
                        r.cols
                    );
                    for row in r.left_rows.iter().take(8) {
                        println!("{}", row.join(" | "));
                    }
                }
                Err(err) => eprintln!("[table] error: {}", err),
            }
        }
        return;
    }

    // 已有实例：把路径转过去然后退出，避免多开窗口
    let cli = cli_paths();
    if ipc::try_forward(&cli) {
        return;
    }
    ipc::seed(cli);

    // 必须在任何窗口创建之前：决定用随包固定版运行时还是系统 WebView2
    let exe_dir = webview2::exe_dir();
    let runtime = webview2::setup_fixed_runtime(&exe_dir);
    #[cfg(windows)]
    let data_dir = webview2::data_dir(&exe_dir);

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(move |app| {
            // 右键菜单多选时 Windows 会分多次启动，这里合并后通知前端
            let handle = app.handle().clone();
            ipc::start_server(move |paths| {
                use tauri::Emitter;
                let _ = handle.emit("cli-open", paths);
            });

            // 窗口不交给配置自动创建（tauri.conf.json 里 create=false），
            // 这样才能把用户数据目录钉在 exe 同级的 EBWebView
            let cfg = app
                .config()
                .app
                .windows
                .first()
                .cloned()
                .ok_or("tauri.conf.json 缺少窗口配置")?;
            let mut builder = tauri::WebviewWindowBuilder::from_config(app.handle(), &cfg)?;
            #[cfg(windows)]
            {
                // 传 exe 目录本身：WebView2 会在其下创建 EBWebView（不要自己再拼一层）
                builder = builder.data_directory(data_dir.clone());
            }
            let win = builder.build()?;
            let _ = win.set_title("Comparer");
            if let Some(dir) = &runtime {
                eprintln!("[webview2] 随包运行时: {}", dir.display());
            }
            #[cfg(windows)]
            eprintln!("[webview2] 用户数据目录: {}\\EBWebView", data_dir.display());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            app_meta,
            remote_fetch,
            remote_list,
            remote_fetch_tree,
            is_remote_path,
            compare_text,
            preview_text,
            compare_folders,
            hex_read,
            hex_stats,
            hex_seek,
            compare_tables,
            compare_merge,
            sync_text_block,
            save_text_lines,
            image_diff,
            copy_path,
            delete_path,
            write_text_file,
            path_exists,
            detect_paths,
            detect_pair,
            compare_documents,
            recompare,
            quick_compare,
            paths_exist,
            shell_menu_status,
            shell_menu_set,
            take_cli_paths
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
