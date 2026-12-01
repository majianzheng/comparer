//! Filesystem operations used by the folder view (copy / delete / save).

use serde::Serialize;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CopyReport {
    pub files: u64,
    pub dirs: u64,
    pub bytes: u64,
    /// 若目标是远程取回的临时文件/目录，复制后回写远端路径。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote: Option<String>,
}

fn copy_file(from: &Path, to: &Path) -> Result<u64, String> {
    if let Some(parent) = to.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("创建目录失败：{e}"))?;
    }
    // Never silently overwrite a read-only target.
    if to.exists() {
        let _ = fs::remove_file(to);
    }
    fs::copy(from, to).map_err(|e| format!("复制失败 {}：{e}", from.display()))
}

fn copy_dir(from: &Path, to: &Path, report: &mut CopyReport) -> Result<(), String> {
    fs::create_dir_all(to).map_err(|e| format!("创建目录失败：{e}"))?;
    report.dirs += 1;
    for entry in fs::read_dir(from).map_err(|e| format!("读取目录失败：{e}"))? {
        let entry = entry.map_err(|e| e.to_string())?;
        let src = entry.path();
        let dst = to.join(entry.file_name());
        let ft = entry.file_type().map_err(|e| e.to_string())?;
        if ft.is_dir() {
            copy_dir(&src, &dst, report)?;
        } else {
            report.bytes += copy_file(&src, &dst)?;
            report.files += 1;
        }
    }
    Ok(())
}

pub fn copy(from: &str, to: &str) -> Result<CopyReport, String> {
    let src = Path::new(from);
    let dst = Path::new(to);
    if !src.exists() {
        return Err(format!("源路径不存在：{from}"));
    }
    let mut report = CopyReport {
        files: 0,
        dirs: 0,
        bytes: 0,
        remote: None,
    };
    if src.is_dir() {
        copy_dir(src, dst, &mut report)?;
    } else {
        report.bytes += copy_file(src, dst)?;
        report.files += 1;
    }
    Ok(report)
}

pub fn delete(path: &str) -> Result<(), String> {
    let p = Path::new(path);
    if !p.exists() {
        return Ok(());
    }
    if p.is_dir() {
        fs::remove_dir_all(p).map_err(|e| format!("删除目录失败：{e}"))
    } else {
        fs::remove_file(p).map_err(|e| format!("删除文件失败：{e}"))
    }
}

pub fn write_text(path: &str, content: &str) -> Result<u64, String> {
    let p = Path::new(path);
    if let Some(parent) = p.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| format!("创建目录失败：{e}"))?;
        }
    }
    fs::write(p, content.as_bytes()).map_err(|e| format!("写入失败：{e}"))?;
    Ok(content.len() as u64)
}

#[allow(dead_code)]
pub fn rename(from: &str, to: &str) -> Result<(), String> {
    if let Some(parent) = Path::new(to).parent() {
        fs::create_dir_all(parent).map_err(|e| format!("创建目录失败：{e}"))?;
    }
    fs::rename(from, to).map_err(|e| format!("重命名失败：{e}"))
}

/// 流式 blake3，返回十六进制摘要（多文件比较判定内容是否一致用）。
pub fn hash_file(path: &str) -> Result<String, String> {
    use std::io::Read;
    let mut f = fs::File::open(path).map_err(|e| format!("{}: {}", path, e))?;
    let mut hasher = blake3::Hasher::new();
    let mut buf = vec![0u8; 256 * 1024];
    loop {
        let n = f.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finalize().to_hex().to_string())
}
