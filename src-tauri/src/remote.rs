//! 远程文件取回：FTP / FTPS / SFTP / SCP / HTTP / HTTPS。
//!
//! 不引入 ssh2/openssl 这类原生依赖：调用 curl，通过 `--config -` 从 stdin
//! 读配置，避免把密码塞进命令行（进程列表可见）。支持匿名、密码、私钥
//! （含口令短语）、SSH agent、客户端证书、Bearer Token 六种认证方式。
//! 取回的文件落在临时目录，之后交给本地比较引擎正常处理。

use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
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

    Ok(RemoteFile {
        path: out.to_string_lossy().to_string(),
        name: safe_name(&req.path),
        size: meta.len(),
    })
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
