//! 单实例 + 命令行参数聚合。
//!
//! 右键菜单多选时，Windows 会为每个文件各启动一次本程序（命令式 verb 的
//! MultiSelectModel=Player 并不保证只启动一次）。这里用本地端口做汇合点：
//! 第一个进程当服务端，后续进程把路径发过去就退出；服务端在 350ms 静默窗口
//! 内把收到的路径合并成一批交给前端，于是“选中 2 个文件 → 右键比较”成立。

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const PORT: u16 = 47654;
const MAGIC: &str = "COMPARER1";

static PENDING: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn addr() -> String {
    format!("127.0.0.1:{}", PORT)
}

fn read_stream(stream: TcpStream) -> Vec<String> {
    let _ = stream.set_read_timeout(Some(Duration::from_millis(300)));
    let mut out = Vec::new();
    let mut reader = BufReader::new(stream);
    let mut first = String::new();
    if reader.read_line(&mut first).is_err() {
        return out;
    }
    if first.trim() != MAGIC {
        return out;
    }
    for line in reader.lines() {
        match line {
            Ok(l) if !l.trim().is_empty() => out.push(l.trim_end_matches('\r').to_string()),
            _ => break,
        }
    }
    out
}

/// 已有实例在跑就把路径转发过去并返回 true（调用方应直接退出）。
pub fn try_forward(paths: &[String]) -> bool {
    if paths.is_empty() {
        return false;
    }
    let socket_addr = match addr().parse() {
        Ok(a) => a,
        Err(_) => return false,
    };
    let mut stream = match TcpStream::connect_timeout(&socket_addr, Duration::from_millis(400)) {
        Ok(s) => s,
        Err(_) => return false,
    };
    let mut payload = String::from(MAGIC);
    payload.push('\n');
    for p in paths {
        payload.push_str(&p.replace(['\n', '\r'], " "));
        payload.push('\n');
    }
    stream.write_all(payload.as_bytes()).is_ok() && stream.flush().is_ok()
}

/// 取走启动期间积压的路径（前端挂载后调用，避免事件早于监听）。
pub fn take_pending() -> Vec<String> {
    PENDING.lock().map(|mut g| std::mem::take(&mut *g)).unwrap_or_default()
}

/// 本进程自带的命令行路径先入队，由前端挂载后取走。
pub fn seed(paths: Vec<String>) {
    if !paths.is_empty() {
        push_pending(paths);
    }
}

fn push_pending(paths: Vec<String>) {
    if let Ok(mut g) = PENDING.lock() {
        g.extend(paths);
    }
}

/// 启动监听线程；`on_batch` 在每批路径聚合完成后调用（用于通知前端）。
pub fn start_server<F>(on_batch: F)
where
    F: Fn(Vec<String>) + Send + 'static,
{
    std::thread::spawn(move || {
        let listener = match TcpListener::bind(addr()) {
            Ok(l) => l,
            Err(_) => return,
        };
        loop {
            match listener.accept() {
                Ok((stream, _)) => {
                    let mut batch = read_stream(stream);
                    // 多选时后续进程会在几十毫秒内陆续到达，静默 350ms 再合并
                    let _ = listener.set_nonblocking(true);
                    let deadline = Instant::now() + Duration::from_millis(350);
                    while Instant::now() < deadline {
                        match listener.accept() {
                            Ok((s, _)) => batch.extend(read_stream(s)),
                            Err(_) => std::thread::sleep(Duration::from_millis(40)),
                        }
                    }
                    let _ = listener.set_nonblocking(false);
                    if !batch.is_empty() {
                        push_pending(batch.clone());
                        on_batch(batch);
                    }
                }
                Err(_) => std::thread::sleep(Duration::from_millis(200)),
            }
        }
    });
}
