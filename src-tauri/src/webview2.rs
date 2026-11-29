//! WebView2 运行时与用户数据目录的定位。
//!
//! 目录约定全部相对 **exe 所在目录**（不看进程工作目录，也不散落到别处）：
//!
//! ```text
//! <安装目录>/
//!   comparer.exe
//!   WebView2Loader.dll      WebView2 加载器（必须与 exe 同目录）
//!   EBWebView/              WebView2 用户数据目录（localStorage / 缓存 / Cookie）
//!   webview2/               可选：固定版运行时（仅离线部署时放，根目录需 msedgewebview2.exe）
//! ```
//!
//! 关键点：`data_directory` 必须传 **exe 所在目录**，不能再拼一层 `EBWebView`——
//! WebView2 会在传入的目录下自己创建 `EBWebView` 子目录，多拼一层就成了
//! `EBWebView/EBWebView`。
//!
//! 两件事都必须在**创建任何窗口之前**完成：
//! - 固定版运行时只能通过环境变量 `WEBVIEW2_BROWSER_EXECUTABLE_FOLDER` 告知加载器；
//! - 数据目录通过 `WebviewWindowBuilder::data_directory` 传入（配置文件的相对路径
//!   是相对 localAppData 的，无法表达“exe 同级”，所以只能代码里指定）。

use std::path::{Path, PathBuf};

/// exe 所在目录；取不到时退化为当前目录。
pub fn exe_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."))
}

/// 规范化成 WebView2Loader 能接受的绝对路径。
/// `canonicalize` 会带 `\\?\` 前缀，加载器不认，必须去掉；分隔符统一成反斜杠。
fn loader_path(p: &Path) -> String {
    let absolute = p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
    let raw = absolute.to_string_lossy().replace('/', "\\");
    raw.strip_prefix(r"\\?\").unwrap_or(&raw).to_string()
}

/// 优先使用随包分发的 WebView2 固定版本运行时（离线机器才需要）。
///
/// - 已由外部显式指定 `WEBVIEW2_BROWSER_EXECUTABLE_FOLDER` 时不动；
/// - exe 同级 `webview2\msedgewebview2.exe` 存在才启用，否则用系统自带 WebView2；
/// - 返回实际使用的运行时目录，便于启动日志。
pub fn setup_fixed_runtime(dir: &Path) -> Option<PathBuf> {
    if let Ok(v) = std::env::var("WEBVIEW2_BROWSER_EXECUTABLE_FOLDER") {
        if !v.trim().is_empty() {
            return Some(PathBuf::from(v));
        }
    }

    for name in ["webview2", "WebView2"] {
        let candidate = dir.join(name);
        if candidate.join("msedgewebview2.exe").is_file() {
            let path = loader_path(&candidate);
            std::env::set_var("WEBVIEW2_BROWSER_EXECUTABLE_FOLDER", &path);
            grant_fixed_runtime_acl(&candidate);
            return Some(PathBuf::from(path));
        }
    }
    None
}

/// WebView2 用户数据目录的**父目录**，WebView2 会在其下创建 `EBWebView`。
///
/// 优先 exe 目录（便携，数据跟着程序走，最终形态就是 `<exe>\EBWebView`）；
/// 若该目录不可写（例如装在 Program Files 且没有权限），回退到
/// `%LOCALAPPDATA%\Comparer`，最终形态 `%LOCALAPPDATA%\Comparer\EBWebView`。
pub fn data_dir(dir: &Path) -> PathBuf {
    if writable(dir) {
        return dir.to_path_buf();
    }
    let fallback = std::env::var("LOCALAPPDATA")
        .map(|p| PathBuf::from(p).join("Comparer"))
        .unwrap_or_else(|_| std::env::temp_dir().join("Comparer"));
    let _ = std::fs::create_dir_all(&fallback);
    fallback
}

fn writable(dir: &Path) -> bool {
    if std::fs::create_dir_all(dir).is_err() {
        return false;
    }
    let probe = dir.join(".comparer-write-test");
    match std::fs::write(&probe, b"1") {
        Ok(_) => {
            let _ = std::fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

/// 给固定版本运行时目录补 AppContainer 读/执行权限（WebView2 120+ 在 Win10 上要求）。
/// 失败不阻断启动：Win11 通常本来就能用，安装脚本里也会再补一次。
fn grant_fixed_runtime_acl(dir: &Path) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        use std::process::Stdio;
        for sid in ["*S-1-15-2-1", "*S-1-15-2-2"] {
            let rule = format!("{}:(OI)(CI)(RX)", sid);
            let _ = std::process::Command::new("icacls")
                .arg(dir)
                .arg("/grant")
                .arg(rule)
                .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
    }
    #[cfg(not(windows))]
    {
        let _ = dir;
    }
}
