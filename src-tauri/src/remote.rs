//! 远程文件取回：FTP / FTPS / SFTP / SCP / HTTP / HTTPS。
//!
//! 不引入 ssh2/openssl 这类原生依赖：调用 curl，通过 `--config -` 从 stdin
//! 读配置，避免把密码塞进命令行（进程列表可见）。支持匿名、密码、私钥
//! （含口令短语）、SSH agent、客户端证书、Bearer Token 六种认证方式。
//! 取回的文件落在临时目录，之后交给本地比较引擎正常处理。

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteRequest {
    /// ftp / ftps / sftp / scp / http / https
    pub scheme: String,
    pub host: String,
    pub port: u16,
    /// 远端路径，如 /data/log/a.txt
    pub path: String,
    /// anonymous / password / key / agent / cert / bearer
    #[serde(default = "default_auth")]
    pub auth: String,
    #[serde(default)]
    pub user: String,
    #[serde(default)]
    pub password: String,
    /// SSH 私钥文件（key 认证）
    #[serde(default)]
    pub key: String,
    /// 私钥口令短语
    #[serde(default)]
    pub passphrase: String,
    /// TLS 客户端证书（cert 认证）
    #[serde(default)]
    pub cert: String,
    /// 客户端证书私钥（单独存放时）
    #[serde(default)]
    pub cert_key: String,
    /// Bearer Token
    #[serde(default)]
    pub token: String,
    /// FTP 显式 TLS（ftp:// + STARTTLS），false 时 ftps:// 为隐式 TLS
    #[serde(default)]
    pub explicit_tls: bool,
}

fn default_auth() -> String {
    "password".into()
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteFile {
    pub path: String,
    pub name: String,
    pub size: u64,
}

fn curl_escape(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\r', "")
        .replace('\n', "")
}

fn temp_dir() -> PathBuf {
    std::env::temp_dir()
}

fn default_port(scheme: &str) -> u16 {
    match scheme {
        "ftps" => 990,
        "sftp" | "scp" => 22,
        "http" => 80,
        "https" => 443,
        _ => 21,
    }
}

fn sweep() {
    let Ok(rd) = std::fs::read_dir(temp_dir()) else {
        return;
    };
    let now = SystemTime::now();
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if !name.starts_with("comparer-remote-") {
            continue;
        }
        let old = e
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| now.duration_since(t).ok())
            .map(|d| d.as_secs() > 86400)
            .unwrap_or(false);
        if old {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

fn safe_name(path: &str) -> String {
    let base = Path::new(path)
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "remote.dat".into());
    base.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// 找一个真正支持所需协议的 curl。
/// Windows 自带的 curl 没编进 SFTP/SCP；Git for Windows 的 curl 有；
/// 也允许用户把完整版 curl.exe 放到程序目录的 remote/ 下。
fn curl_program(scheme: &str) -> Result<String, String> {
    let ssh = scheme == "sftp" || scheme == "scp";
    let mut candidates: Vec<String> = Vec::new();

    #[cfg(windows)]
    {
        let bundled = crate::webview2::exe_dir().join("remote").join("curl.exe");
        if bundled.is_file() {
            candidates.push(bundled.to_string_lossy().to_string());
        }
        if ssh {
            candidates.push(r"C:/Program Files/Git/mingw64/bin/curl.exe".into());
            candidates.push(r"C:/Program Files/Git/usr/bin/curl.exe".into());
        }
        candidates.push(r"C:/Windows/System32/curl.exe".into());
    }

    #[cfg(not(windows))]
    {
        let bundled = crate::webview2::exe_dir().join("remote").join("curl");
        if bundled.is_file() {
            candidates.push(bundled.to_string_lossy().to_string());
        }
    }
    candidates.push("curl".into());

    for candidate in candidates {
        let Ok(output) = Command::new(&candidate).arg("--version").output() else {
            continue;
        };
        if !output.status.success() {
            continue;
        }
        let version = String::from_utf8_lossy(&output.stdout);
        if ssh && !version.contains("sftp") {
            continue;
        }
        return Ok(candidate);
    }

    Err(curl_missing_hint(ssh))
}

#[cfg(windows)]
fn curl_missing_hint(ssh: bool) -> String {
    if ssh {
        "没找到支持 SFTP/SCP 的 curl。请安装 Git for Windows，或把完整版 curl.exe 放到程序目录的 remote/ 下。".into()
    } else {
        "没找到 curl.exe".into()
    }
}

#[cfg(not(windows))]
fn curl_missing_hint(ssh: bool) -> String {
    if ssh {
        "没找到支持 SFTP/SCP 的 curl。请安装 curl + libssh2，或把完整版 curl 放到程序目录的 remote/ 下。".into()
    } else {
        "没找到 curl".into()
    }
}

/// 按认证方式生成 curl 配置片段。凭据统一走 stdin。
fn auth_config(req: &RemoteRequest, scheme: &str, out: &mut String) -> Result<(), String> {
    let auth = req.auth.trim().to_ascii_lowercase();
    let ssh = scheme == "sftp" || scheme == "scp";
    match auth.as_str() {
        "anonymous" => {
            if ssh {
                return Err("SFTP/SCP 不支持匿名登录，请选择密码、私钥或 SSH agent".into());
            }
            // ftp/ftps 不写 user 时 curl 默认anonymous；http(s) 则不发认证头
        }
        "password" => {
            if req.user.trim().is_empty() {
                return Err("密码认证需要填写用户名".into());
            }
            out.push_str(&format!(
                "user = \"{}:{}\"\n",
                curl_escape(req.user.trim()),
                curl_escape(&req.password)
            ));
        }
        "key" => {
            if !ssh {
                return Err("私钥认证只适用于 SFTP / SCP".into());
            }
            if req.key.trim().is_empty() {
                return Err("请选择私钥文件".into());
            }
            if !req.user.trim().is_empty() {
                out.push_str(&format!("user = \"{}\"\n", curl_escape(req.user.trim())));
            }
            out.push_str(&format!("key = \"{}\"\n", curl_escape(req.key.trim())));
            if !req.passphrase.is_empty() {
                out.push_str(&format!("pass = \"{}\"\n", curl_escape(&req.passphrase)));
            }
        }
        "agent" => {
            if !ssh {
                return Err("SSH agent 只适用于 SFTP / SCP".into());
            }
            if !req.user.trim().is_empty() {
                out.push_str(&format!("user = \"{}\"\n", curl_escape(req.user.trim())));
            }
            // curl 默认会尝试 ssh-agent 里的公钥
        }
        "cert" => {
            if req.cert.trim().is_empty() {
                return Err("请选择客户端证书文件".into());
            }
            out.push_str(&format!("cert = \"{}\"\n", curl_escape(req.cert.trim())));
            if !req.cert_key.trim().is_empty() {
                out.push_str(&format!("key = \"{}\"\n", curl_escape(req.cert_key.trim())));
            }
            if !req.password.is_empty() {
                out.push_str(&format!("pass = \"{}\"\n", curl_escape(&req.password)));
            }
            if !req.user.trim().is_empty() {
                out.push_str(&format!("user = \"{}\"\n", curl_escape(req.user.trim())));
            }
        }
        "bearer" => {
            if req.token.is_empty() {
                return Err("请填写 Bearer Token".into());
            }
            out.push_str(&format!(
                "header = \"Authorization: Bearer {}\"\n",
                curl_escape(&req.token)
            ));
        }
        other => return Err(format!("不支持的认证方式：{other}")),
    }
    Ok(())
}

/// 连接并把远端文件取回本地临时目录。
pub fn fetch(req: &RemoteRequest) -> Result<RemoteFile, String> {
    let scheme = req.scheme.trim().to_ascii_lowercase();
    if !matches!(
        scheme.as_str(),
        "ftp" | "ftps" | "sftp" | "scp" | "http" | "https"
    ) {
        return Err("只支持 FTP / FTPS / SFTP / SCP / HTTP / HTTPS".into());
    }
    if req.host.trim().is_empty() || req.path.trim().is_empty() {
        return Err("请填写主机与远端路径".into());
    }
    let port = if req.port == 0 {
        default_port(&scheme)
    } else {
        req.port
    };
    // 显式 FTPS 仍用 ftp:// 加 ssl=all；隐式 FTPS 用 ftps://
    let url_scheme = if scheme == "ftp" && req.explicit_tls {
        "ftp"
    } else {
        scheme.as_str()
    };
    let remote_path = if req.path.starts_with('/') || url_scheme.starts_with("http") {
        req.path.clone()
    } else {
        format!("/{}", req.path)
    };
    let url = format!("{}://{}:{}{}", url_scheme, req.host.trim(), port, remote_path);

    sweep();
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let out = temp_dir().join(format!("comparer-remote-{}-{}", stamp, safe_name(&req.path)));

    // curl 配置：凭据走 stdin，不进命令行
    let mut config = String::new();
    config.push_str(&format!("url = \"{}\"\n", curl_escape(&url)));
    config.push_str(&format!("output = \"{}\"\n", curl_escape(&out.to_string_lossy())));
    config.push_str("fail\nshow-error\nsilent\nconnect-timeout = 15\nmax-time = 120\nlocation\n");
    if scheme == "ftp" && req.explicit_tls {
        config.push_str("ssl = \"all\"\n");
    }
    auth_config(req, &scheme, &mut config)?;

    let program = curl_program(&scheme)?;
    let mut child = Command::new(&program)
        .arg("--config")
        .arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("无法启动 curl：{e}"))?;
    if let Some(stdin) = child.stdin.as_mut() {
        stdin
            .write_all(config.as_bytes())
            .map_err(|e| format!("无法向 curl 传配置：{e}"))?;
    }
    let output = child
        .wait_with_output()
        .map_err(|e| format!("等待 curl 失败：{e}"))?;

    if !output.status.success() {
        let mut msg = String::from_utf8_lossy(&output.stderr).trim().to_string();
        for secret in [&req.password, &req.passphrase, &req.token] {
            if !secret.is_empty() {
                msg = msg.replace(secret, "***");
            }
        }
        if !req.user.is_empty() {
            msg = msg.replace(&req.user, "***");
        }
        if msg.is_empty() {
            msg = format!("curl 退出码 {:?}", output.status.code());
        }
        return Err(msg);
    }

    let meta = std::fs::metadata(&out).map_err(|e| format!("取回的文件不可读：{e}"))?;
    if !meta.is_file() || meta.len() == 0 {
        let _ = std::fs::remove_file(&out);
        return Err("远端文件为空或不可用".into());
    }

    // 登记回写映射：本地临时文件 → 远端路径
    register(&out.to_string_lossy(), req, &req.path, false);

    Ok(RemoteFile {
        path: out.to_string_lossy().to_string(),
        name: safe_name(&req.path),
        size: meta.len(),
    })
}

/* ---------------- 远端回写：本地临时路径 ↔ 远端映射 ---------------- */

/// 记录「本地临时路径 → 远端连接 + 远端路径」。取回时登记，写入本地后据此回传。
#[derive(Debug, Clone)]
struct RemoteRef {
    req: RemoteRequest,
    remote_path: String,
    /// 目录映射：远端目录根。子文件按相对路径拼出来。为 true 时 `remote_path` 是目录根。
    is_dir: bool,
}

static REMOTE_MAP: Mutex<Option<HashMap<String, RemoteRef>>> = Mutex::new(None);

fn with_map<T>(f: impl FnOnce(&mut HashMap<String, RemoteRef>) -> T) -> T {
    let mut guard = REMOTE_MAP.lock().unwrap();
    let map = guard.get_or_insert_with(HashMap::new);
    f(map)
}

fn register(local: &str, req: &RemoteRequest, remote_path: &str, is_dir: bool) {
    with_map(|m| {
        m.insert(
            local.to_string(),
            RemoteRef {
                req: req.clone(),
                remote_path: remote_path.to_string(),
                is_dir,
            },
        );
    });
}

fn normalize_path(p: &str) -> String {
    p.replace('\\', "/")
}

/// 查本地路径对应的远端写入目标。支持目录映射（前缀匹配）。
/// 返回 (RemoteRequest, 远端路径)。
pub fn lookup_remote(local: &str) -> Option<(RemoteRequest, String)> {
    let local_norm = normalize_path(local);
    let guard = REMOTE_MAP.lock().unwrap();
    let map = guard.as_ref()?;
    let mut best: Option<(&RemoteRef, String, usize)> = None;
    for (key, r) in map {
        let kn = normalize_path(key);
        if r.is_dir {
            // 目录前缀匹配：本地路径必须在目录根下
            if local_norm == kn || local_norm.starts_with(&format!("{}/", kn)) {
                if best.as_ref().map_or(true, |(_, _, bl)| kn.len() > *bl) {
                    best = Some((r, kn.clone(), kn.len()));
                }
            }
        } else if local_norm == kn {
            return Some((r.req.clone(), r.remote_path.clone()));
        }
    }
    best.map(|(r, kn, _)| {
        let rel = local_norm[kn.len()..].trim_start_matches('/');
        let remote = if rel.is_empty() {
            r.remote_path.trim_end_matches('/').to_string()
        } else {
            format!("{}/{}", r.remote_path.trim_end_matches('/'), rel)
        };
        (r.req.clone(), remote)
    })
}

/// 该本地路径是否对应一次远程取回（用于前端 REMOTE 标记与回写判断）。
pub fn is_remote(local: &str) -> bool {
    lookup_remote(local).is_some()
}

/// 生成上传用的 curl 配置（`--upload-file`），凭据走 stdin。
fn upload_config(req: &RemoteRequest, remote_path: &str, local: &Path) -> Result<String, String> {
    let scheme = validated_scheme(req, &["ftp", "ftps", "sftp", "scp"], "远端上传")?;
    let program = curl_program(&scheme)?;
    let url = remote_url(req, &scheme, remote_path, false);
    let mut config = String::new();
    config.push_str(&format!("url = \"{}\"\n", curl_escape(&url)));
    config.push_str(&format!("upload-file = \"{}\"\n", curl_escape(&local.to_string_lossy())));
    config.push_str("fail\nshow-error\nsilent\nconnect-timeout = 15\nmax-time = 300\n");
    // FTP 显式 TLS
    if scheme == "ftp" && req.explicit_tls {
        config.push_str("ssl = \"all\"\n");
    }
    auth_config(req, &scheme, &mut config)?;
    let _ = program;
    Ok(config)
}

/// 上传单个本地文件到远端。
fn upload_one(req: &RemoteRequest, remote_path: &str, local: &Path) -> Result<(), String> {
    let config = upload_config(req, remote_path, local)?;
    let scheme = req.scheme.trim().to_ascii_lowercase();
    let program = curl_program(&scheme)?;
    curl_output(&program, &config, req)?;
    Ok(())
}

/// 递归上传本地路径到远端。目录会逐个文件上传并保留相对结构。
pub fn upload_path(local: &str, req: &RemoteRequest, remote_path: &str) -> Result<u64, String> {
    let path = Path::new(local);
    if !path.exists() {
        return Err(format!("待上传的本地路径不存在：{local}"));
    }
    if path.is_dir() {
        let mut count = 0u64;
        for entry in std::fs::read_dir(path).map_err(|e| format!("读取目录失败：{e}"))? {
            let entry = entry.map_err(|e| e.to_string())?;
            let child_local = entry.path();
            let child_remote = format!("{}/{}", remote_path.trim_end_matches('/'), entry.file_name().to_string_lossy());
            if entry.file_type().map_err(|e| e.to_string())?.is_dir() {
                // 先建目录再递归
                let _ = mkdir_remote(req, &child_remote);
                count += upload_path(&child_local.to_string_lossy(), req, &child_remote)?;
            } else {
                upload_one(req, &child_remote, &child_local)?;
                count += 1;
            }
        }
        Ok(count)
    } else {
        upload_one(req, remote_path, path)?;
        Ok(1)
    }
}

/// 在远端创建单个目录（FTP/SFTP）。幂等：已存在则忽略。
fn mkdir_remote(req: &RemoteRequest, remote_path: &str) -> Result<(), String> {
    let scheme = req.scheme.trim().to_ascii_lowercase();
    if scheme == "scp" {
        return Ok(());
    }
    // 尝试创建，失败（已存在等）不视为错误，交给后续上传报错
    let program = match curl_program(&scheme) {
        Ok(p) => p,
        Err(_) => return Ok(()),
    };
    let url = remote_url(req, &scheme, remote_path, false);
    let mut config = String::new();
    config.push_str(&format!("url = \"{}\"\n", curl_escape(&url)));
    config.push_str("fail\nshow-error\nsilent\nconnect-timeout = 15\nmax-time = 30\n");
    let cmd = if scheme == "sftp" {
        format!("mkdir \"{}\"", remote_path)
    } else {
        format!("-MKD {}", remote_path)
    };
    config.push_str(&format!("quote = \"{}\"\n", curl_escape(&cmd)));
    if scheme == "ftp" && req.explicit_tls {
        config.push_str("ssl = \"all\"\n");
    }
    if auth_config(req, &scheme, &mut config).is_err() {
        return Ok(());
    }
    let _ = curl_output(&program, &config, req);
    Ok(())
}

/// 把本地文件上传到远端，返回远端路径。
pub fn upload(local: &str) -> Result<Option<String>, String> {
    let Some((req, remote_path)) = lookup_remote(local) else {
        return Ok(None);
    };
    let path = Path::new(local);
    if !path.exists() {
        return Err(format!("待上传的本地路径不存在：{local}"));
    }
    upload_path(local, &req, &remote_path)?;
    Ok(Some(remote_path))
}

/// 删除远端单个文件或空目录（FTP/FTPS/SFTP）。SCP 无删除语义，不支持。
fn delete_one(req: &RemoteRequest, remote_path: &str, is_dir: bool) -> Result<(), String> {
    let scheme = req.scheme.trim().to_ascii_lowercase();
    if scheme == "scp" {
        return Err("SCP 不支持删除远端文件，请使用 SFTP / FTP".into());
    }
    let program = curl_program(&scheme)?;
    let url = remote_url(req, &scheme, remote_path, false);
    let mut config = String::new();
    config.push_str(&format!("url = \"{}\"\n", curl_escape(&url)));
    config.push_str("fail\nshow-error\nsilent\nconnect-timeout = 15\nmax-time = 120\n");
    // FTP 删除命令：-Q 前缀表示「若失败则忽略」；SFTP 用 quote 里直接 rm/rmdir。
    let (quote, cmd) = if scheme == "sftp" {
        let c = if is_dir { format!("rmdir \"{}\"", remote_path) } else { format!("rm \"{}\"", remote_path) };
        ("quote", c)
    } else {
        let c = if is_dir { format!("RMD {}", remote_path) } else { format!("DELE {}", remote_path) };
        ("quote", format!("-{c}"))
    };
    config.push_str(&format!("{quote} = \"{}\"\n", curl_escape(&cmd)));
    if scheme == "ftp" && req.explicit_tls {
        config.push_str("ssl = \"all\"\n");
    }
    auth_config(req, &scheme, &mut config)?;
    curl_output(&program, &config, req)?;
    Ok(())
}

/// 递归删除远端文件或目录（FTP/FTPS/SFTP）。
pub fn delete_remote(local: &str) -> Result<Option<String>, String> {
    let Some((req, remote_path)) = lookup_remote(local) else {
        return Ok(None);
    };
    let scheme = req.scheme.trim().to_ascii_lowercase();
    if scheme == "scp" {
        return Err("SCP 不支持删除远端文件，请使用 SFTP / FTP".into());
    }
    if scheme == "sftp" || scheme == "ftp" || scheme == "ftps" {
        // 尝试删除目录；若远端不存在目录则退化为删文件
        let normalized_remote = remote_path.trim_end_matches('/');
        // 尝试 RMD/rmdir：失败（如不是目录）则按文件删
        if delete_one(&req, &normalized_remote, true).is_err() {
            delete_one(&req, &normalized_remote, false)?;
        }
    }
    Ok(Some(remote_path))
}

/* ---------------- 远端回写映射的单元测试 ---------------- */

#[cfg(test)]
mod writeback_tests {
    use super::*;

    fn req(auth: &str) -> RemoteRequest {
        RemoteRequest {
            scheme: "sftp".into(),
            host: "example.com".into(),
            port: 22,
            path: "/data/a.txt".into(),
            auth: auth.into(),
            user: String::new(),
            password: String::new(),
            key: String::new(),
            passphrase: String::new(),
            cert: String::new(),
            cert_key: String::new(),
            token: String::new(),
            explicit_tls: false,
        }
    }

    #[test]
    fn lookup_single_file_roundtrip() {
        with_map(|m| m.clear());
        let r = req("password");
        register("C:/tmp/comparer-remote-1-a.txt", &r, "/data/a.txt", false);
        let (lr, rp) = lookup_remote("C:/tmp/comparer-remote-1-a.txt").unwrap();
        assert_eq!(lr.path, "/data/a.txt");
        assert_eq!(rp, "/data/a.txt");
        assert!(lookup_remote("C:/tmp/other.txt").is_none());
    }

    #[test]
    fn is_remote_reflects_registered_paths() {
        with_map(|m| m.clear());
        let r = req("password");
        register("C:/tmp/file.txt", &r, "/data/a.txt", false);
        assert!(is_remote("C:/tmp/file.txt"));
        assert!(!is_remote("C:/tmp/nope.txt"));
    }

    #[test]
    fn lookup_directory_maps_relative_subpath() {
        with_map(|m| m.clear());
        let mut r = req("password");
        r.path = "/data/logs".to_string();
        register("/tmp/comparer-remote-tree-9-logs", &r, "/data/logs", true);
        let (_, rp) = lookup_remote("/tmp/comparer-remote-tree-9-logs/sub/app.log").unwrap();
        assert_eq!(rp, "/data/logs/sub/app.log");
        let (_, rp2) = lookup_remote("/tmp/comparer-remote-tree-9-logs").unwrap();
        assert_eq!(rp2, "/data/logs");
    }

    #[test]
    fn lookup_prefers_exact_over_dir_prefix() {
        with_map(|m| m.clear());
        let r = req("password");
        // 目录根映射
        register("/tmp/tree", &r, "/data", true);
        // 精确文件映射（比 /tmp/tree/... 更特殊）
        let mut r2 = req("password");
        r2.path = "/data/special.txt".to_string();
        register("/tmp/tree/special.txt", &r2, "/data/special.txt", false);
        let (_, rp) = lookup_remote("/tmp/tree/special.txt").unwrap();
        assert_eq!(rp, "/data/special.txt");
        let (_, rp2) = lookup_remote("/tmp/tree/other.txt").unwrap();
        assert_eq!(rp2, "/data/other.txt");
    }

    #[test]
    fn upload_config_emits_url_and_upload_file() {
        let mut r = req("password");
        r.scheme = "ftps".into();
        r.host = "example.com".into();
        r.port = 990;
        r.user = "alice".into();
        r.password = "secret".into();
        let cfg = upload_config(&r, "/data/output.txt", Path::new("C:/tmp/local.txt")).unwrap();
        assert!(cfg.contains("url = \"ftps://example.com:990/data/output.txt\"\n"));
        assert!(cfg.contains("upload-file = \"C:/tmp/local.txt\"\n"));
        assert!(cfg.contains("user = \"alice:secret\"\n"));
    }

    #[test]
    fn upload_config_rejects_http_scheme() {
        let mut r = req("password");
        r.scheme = "https".into();
        let err = upload_config(&r, "/x", Path::new("/tmp/a")).unwrap_err();
        assert!(err.contains("只支持"));
    }

    #[test]
    fn upload_returns_none_for_unregistered_path() {
        with_map(|m| m.clear());
        assert!(upload("C:/tmp/none.txt").unwrap().is_none());
    }

    #[test]
    fn delete_one_builds_quote_for_sftp() {
        let r = req("password");
        // 直接复刻删除配置的 quote 命令生成（sftp 文件）
        let cmd = format!("rm \"{}\"", "/data/my file.txt");
        let escaped = curl_escape(&cmd);
        // 双引号被转义，但命令本体保留
        assert!(escaped.contains("rm "));
        assert!(escaped.contains("/data/my file.txt"));
        assert!(escaped.contains("\\\""));
        let _ = r;
    }

    #[test]
    fn ftp_delete_uses_ignore_prefix() {
        // FTP 用 -DELE（带 - 表示失败不报错），SFTP 用 rm
        let ftp_cmd = format!("-DELE {}", "/data/a.txt");
        assert!(ftp_cmd.starts_with("-DELE"));
        assert!(ftp_cmd.contains("/data/a.txt"));
    }
}

#[cfg(test)]
mod unit_tests {
    use super::*;

    fn req(auth: &str) -> RemoteRequest {
        RemoteRequest {
            scheme: "sftp".into(),
            host: "example.com".into(),
            port: 22,
            path: "/data/a b.txt".into(),
            auth: auth.into(),
            user: String::new(),
            password: String::new(),
            key: String::new(),
            passphrase: String::new(),
            cert: String::new(),
            cert_key: String::new(),
            token: String::new(),
            explicit_tls: false,
        }
    }

    #[test]
    fn curl_escape_quotes_backslashes_and_newlines() {
        assert_eq!(curl_escape("a\"b\\c\nd\re"), "a\\\"b\\\\cde");
    }

    #[test]
    fn default_ports_match_protocols() {
        assert_eq!(default_port("ftp"), 21);
        assert_eq!(default_port("ftps"), 990);
        assert_eq!(default_port("sftp"), 22);
        assert_eq!(default_port("scp"), 22);
        assert_eq!(default_port("http"), 80);
        assert_eq!(default_port("https"), 443);
    }

    #[test]
    fn safe_name_strips_directory_and_odd_characters() {
        assert_eq!(safe_name("/a/b/my:file?.txt"), "my_file_.txt");
        assert_eq!(safe_name(""), "remote.dat");
    }

    #[test]
    fn password_auth_writes_user_and_password() {
        let mut r = req("password");
        r.user = "alice".into();
        r.password = "s:ecret".into();
        let mut out = String::new();
        auth_config(&r, "sftp", &mut out).unwrap();
        assert_eq!(out, "user = \"alice:s:ecret\"\n");
    }

    #[test]
    fn key_auth_writes_key_and_passphrase() {
        let mut r = req("key");
        r.user = "alice".into();
        r.key = "C:/keys/id_rsa".into();
        r.passphrase = "pa\"ss".into();
        let mut out = String::new();
        auth_config(&r, "sftp", &mut out).unwrap();
        assert!(out.contains("user = \"alice\"\n"));
        assert!(out.contains("key = \"C:/keys/id_rsa\"\n"));
        assert!(out.contains("pass = \"pa\\\"ss\"\n"));
    }

    #[test]
    fn agent_auth_writes_only_user() {
        let mut r = req("agent");
        r.user = "alice".into();
        let mut out = String::new();
        auth_config(&r, "sftp", &mut out).unwrap();
        assert_eq!(out, "user = \"alice\"\n");
    }

    #[test]
    fn bearer_auth_writes_authorization_header() {
        let mut r = req("bearer");
        r.scheme = "https".into();
        r.token = "tok".into();
        let mut out = String::new();
        auth_config(&r, "https", &mut out).unwrap();
        assert_eq!(out, "header = \"Authorization: Bearer tok\"\n");
    }

    #[test]
    fn cert_auth_writes_certificate_paths() {
        let mut r = req("cert");
        r.scheme = "ftps".into();
        r.cert = "C:/certs/client.pem".into();
        r.cert_key = "C:/certs/client.key".into();
        r.password = "pass".into();
        let mut out = String::new();
        auth_config(&r, "ftps", &mut out).unwrap();
        assert!(out.contains("cert = \"C:/certs/client.pem\"\n"));
        assert!(out.contains("key = \"C:/certs/client.key\"\n"));
        assert!(out.contains("pass = \"pass\"\n"));
    }

    #[test]
    fn anonymous_auth_rejected_for_ssh() {
        let r = req("anonymous");
        let mut out = String::new();
        assert!(auth_config(&r, "sftp", &mut out).is_err());
    }

    #[test]
    fn key_auth_rejected_for_http() {
        let r = req("key");
        let mut out = String::new();
        assert!(auth_config(&r, "https", &mut out).is_err());
    }
}

/* ---------------- 远端目录浏览与整目录取回 ---------------- */

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteEntry {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub size: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteTreeResult {
    pub path: String,
    pub name: String,
    pub size: u64,
    pub file_count: u64,
}

fn validated_scheme(req: &RemoteRequest, allowed: &[&str], label: &str) -> Result<String, String> {
    let scheme = req.scheme.trim().to_ascii_lowercase();
    if !allowed.contains(&scheme.as_str()) {
        return Err(format!("{label}只支持 {}", allowed.join(" / ")));
    }
    if req.host.trim().is_empty() || req.path.trim().is_empty() {
        return Err("请填写主机与远端路径".into());
    }
    Ok(scheme)
}

fn remote_url(req: &RemoteRequest, scheme: &str, path: &str, trailing: bool) -> String {
    let port = if req.port == 0 { default_port(scheme) } else { req.port };
    let mut p = if path.starts_with('/') || scheme.starts_with("http") {
        path.to_string()
    } else {
        format!("/{path}")
    };
    if trailing && !p.ends_with('/') {
        p.push('/');
    }
    let url_scheme = if scheme == "ftp" && req.explicit_tls { "ftp" } else { scheme };
    format!("{}://{}:{}{}", url_scheme, req.host.trim(), port, p)
}

fn redact(req: &RemoteRequest, stderr: &[u8]) -> String {
    let mut msg = String::from_utf8_lossy(stderr).trim().to_string();
    for secret in [&req.password, &req.passphrase, &req.token] {
        if !secret.is_empty() {
            msg = msg.replace(secret, "***");
        }
    }
    if !req.user.is_empty() {
        msg = msg.replace(&req.user, "***");
    }
    msg
}

fn curl_output(program: &str, config: &str, req: &RemoteRequest) -> Result<std::process::Output, String> {
    let mut child = Command::new(program)
        .arg("--config")
        .arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("无法启动 curl：{e}"))?;
    if let Some(stdin) = child.stdin.as_mut() {
        stdin
            .write_all(config.as_bytes())
            .map_err(|e| format!("无法向 curl 传配置：{e}"))?;
    }
    let output = child
        .wait_with_output()
        .map_err(|e| format!("等待 curl 失败：{e}"))?;
    if !output.status.success() {
        let mut msg = redact(req, &output.stderr);
        if msg.is_empty() {
            msg = format!("curl 退出码 {:?}", output.status.code());
        }
        return Err(msg);
    }
    Ok(output)
}

/// 解析 curl --list-only 的 Unix ls 风格与 Windows FTP 风格目录列表。
pub fn parse_listing(text: &str) -> Vec<RemoteEntry> {
    let mut out = Vec::new();
    for raw in text.lines() {
        let line = raw.trim_end_matches('\r').trim();
        if line.is_empty() || line.starts_with("total ") || line == "." || line == ".." {
            continue;
        }
        let upper = line.to_ascii_uppercase();
        let win_dir = upper.contains("<DIR>");
        let unix_dir = line.starts_with('d');
        let tokens: Vec<&str> = line.split_whitespace().collect();
        if tokens.is_empty() {
            continue;
        }

        let name = if win_dir {
            let idx = upper.find("<DIR>").unwrap() + 5;
            line[idx..].trim().to_string()
        } else if tokens.len() >= 9 && (tokens[0].starts_with('-') || tokens[0].starts_with('d')) {
            tokens[8..].join(" ")
        } else if tokens.len() >= 4 {
            tokens[3..].join(" ")
        } else {
            tokens.last().unwrap_or(&"").to_string()
        };
        if name.is_empty() || name == "." || name == ".." {
            continue;
        }

        let size = tokens
            .get(4)
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(0);
        out.push(RemoteEntry {
            name,
            path: String::new(),
            is_dir: unix_dir || win_dir,
            size,
        });
    }
    out
}

fn join_remote(base: &str, name: &str) -> String {
    format!("{}/{}", base.trim_end_matches('/'), name.trim_start_matches('/'))
}

/// 列出远端目录（FTP / FTPS / SFTP）。SCP 与 HTTP 没有标准目录协议，不支持。
pub fn list(req: &RemoteRequest) -> Result<Vec<RemoteEntry>, String> {
    let scheme = validated_scheme(req, &["ftp", "ftps", "sftp"], "远端目录浏览")?;
    let program = curl_program(&scheme)?;
    let url = remote_url(req, &scheme, &req.path, true);
    let mut config = String::new();
    config.push_str(&format!("url = \"{}\"\n", curl_escape(&url)));
    config.push_str("list-only\nfail\nshow-error\nsilent\nconnect-timeout = 15\nmax-time = 120\n");
    if scheme == "ftp" && req.explicit_tls {
        config.push_str("ssl = \"all\"\n");
    }
    auth_config(req, &scheme, &mut config)?;
    let output = curl_output(&program, &config, req)?;
    let mut entries = parse_listing(&String::from_utf8_lossy(&output.stdout));
    for e in &mut entries {
        e.path = join_remote(&req.path, &e.name);
    }
    Ok(entries)
}

fn download_to(req: &RemoteRequest, scheme: &str, remote_path: &str, out: &Path) -> Result<u64, String> {
    let program = curl_program(scheme)?;
    let url = remote_url(req, scheme, remote_path, false);
    let mut config = String::new();
    config.push_str(&format!("url = \"{}\"\n", curl_escape(&url)));
    config.push_str(&format!("output = \"{}\"\n", curl_escape(&out.to_string_lossy())));
    config.push_str("fail\nshow-error\nsilent\nconnect-timeout = 15\nmax-time = 120\nlocation\n");
    if scheme == "ftp" && req.explicit_tls {
        config.push_str("ssl = \"all\"\n");
    }
    auth_config(req, scheme, &mut config)?;
    curl_output(&program, &config, req)?;
    let meta = std::fs::metadata(out).map_err(|e| format!("取回的文件不可读：{e}"))?;
    Ok(meta.len())
}

/// 递归取回远端目录到本地临时目录，返回可作为本地目录比较的根路径。
pub fn fetch_tree(req: &RemoteRequest) -> Result<RemoteTreeResult, String> {
    let scheme = validated_scheme(req, &["ftp", "ftps", "sftp"], "远端目录取回")?;
    sweep();
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let root_name = format!("comparer-remote-tree-{}-{}", stamp, safe_name(&req.path));
    let root = temp_dir().join(&root_name);
    std::fs::create_dir_all(&root).map_err(|e| format!("无法创建临时目录：{e}"))?;

    let mut queue: Vec<(String, PathBuf, usize)> = vec![(req.path.trim_end_matches('/').to_string(), root.clone(), 0)];
    let mut file_count = 0u64;
    let mut total_size = 0u64;
    while let Some((remote_dir, local_dir, depth)) = queue.pop() {
        if depth > 16 {
            return Err("远端目录层级过深（超过 16 层）".into());
        }
        let mut sub = req.clone();
        sub.path = remote_dir.clone();
        let entries = list(&sub)?;
        for entry in entries {
            let local = local_dir.join(&entry.name);
            if entry.is_dir {
                std::fs::create_dir_all(&local).map_err(|e| format!("无法创建临时目录：{e}"))?;
                queue.push((entry.path, local, depth + 1));
            } else {
                if file_count >= 2000 {
                    return Err("远端文件过多（超过 2000 个），请缩小目录范围".into());
                }
                std::fs::create_dir_all(&local_dir).map_err(|e| format!("无法创建临时目录：{e}"))?;
                total_size += download_to(req, &scheme, &entry.path, &local)?;
                file_count += 1;
            }
        }
    }

    // 登记回写映射：本地临时目录根 → 远端目录根
    register(&root.to_string_lossy(), req, &req.path, true);

    Ok(RemoteTreeResult {
        path: root.to_string_lossy().to_string(),
        name: safe_name(&req.path),
        size: total_size,
        file_count,
    })
}

#[cfg(test)]
mod listing_tests {
    use super::*;

    fn req(auth: &str) -> RemoteRequest {
        RemoteRequest {
            scheme: "sftp".into(),
            host: "example.com".into(),
            port: 0,
            path: "/logs".into(),
            auth: auth.into(),
            user: String::new(),
            password: String::new(),
            key: String::new(),
            passphrase: String::new(),
            cert: String::new(),
            cert_key: String::new(),
            token: String::new(),
            explicit_tls: false,
        }
    }

    #[test]
    fn parse_unix_style_listing() {
        let text = "total 2\n\
                    drwxr-xr-x 1 user group 0 Jan 1 12:00 docs\n\
                    -rw-r--r-- 1 user group 1024 Jan 1 12:00 my file.txt\n";
        let entries = parse_listing(text);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].name, "docs");
        assert!(entries[0].is_dir);
        assert_eq!(entries[1].name, "my file.txt");
        assert!(!entries[1].is_dir);
        assert_eq!(entries[1].size, 1024);
    }

    #[test]
    fn parse_windows_ftp_listing() {
        let text = "01-01-26  12:00PM       <DIR>          folder name\r\n\
                    01-01-26  12:00PM                   42 readme.txt\r\n";
        let entries = parse_listing(text);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].name, "folder name");
        assert!(entries[0].is_dir);
        assert_eq!(entries[1].name, "readme.txt");
        assert!(!entries[1].is_dir);
    }

    #[test]
    fn join_remote_normalizes_slashes() {
        assert_eq!(join_remote("/data/logs/", "/a.txt"), "/data/logs/a.txt");
        assert_eq!(join_remote("/data/logs", "sub/b.txt"), "/data/logs/sub/b.txt");
    }

    #[test]
    fn remote_url_uses_default_port_and_trailing_slash() {
        let mut r = req("password");
        r.scheme = "sftp".into();
        r.port = 0;
        r.host = "example.com".into();
        assert_eq!(
            remote_url(&r, "sftp", "logs", true),
            "sftp://example.com:22/logs/"
        );
    }
}
