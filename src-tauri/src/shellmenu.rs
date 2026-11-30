#![cfg(windows)]

//! Windows 资源管理器右键菜单注册（HKCU，无需管理员）。
//!
//! 注册三个命令式 verb：
//! - `*\shell\Comparer`                     文件 → 比较（可多选，靠 ipc 模块聚合）
//! - `Directory\shell\Comparer`             文件夹 → 比较
//! - `Directory\Background\shell\Comparer`  文件夹空白处 → 打开 Comparer
//!
//! 说明：命令式 verb 在 Win11 会落在「显示更多选项」(Shift+F10) 里。
//! Win11 一级菜单需要 COM 的 IExplorerCommand 或稀疏 MSIX 包，暂未实现。

use std::ffi::OsStr;
use std::path::Path;
use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WRITE};
use winreg::RegKey;

const FILE_VERB: &str = r"Software\Classes\*\shell\Comparer";
const DIR_VERB: &str = r"Software\Classes\Directory\shell\Comparer";
const BG_VERB: &str = r"Software\Classes\Directory\Background\shell\Comparer";

fn classes() -> RegKey {
    RegKey::predef(HKEY_CURRENT_USER)
}

fn write_verb(path: &str, label: &str, exe: &str, args: &str) -> Result<(), String> {
    let root = classes();
    let (key, _) = root
        .create_subkey_with_flags(path, KEY_WRITE)
        .map_err(|e| format!("创建注册表项失败 {}: {}", path, e))?;
    key.set_value("", &label).map_err(|e| e.to_string())?;
    key.set_value("Icon", &exe).map_err(|e| e.to_string())?;
    // Player：多选时尽量单次启动（即便被拆成多次，ipc 模块也会合并）
    key.set_value("MultiSelectModel", &"Player").map_err(|e| e.to_string())?;
    let (cmd, _) = key.create_subkey("command").map_err(|e| e.to_string())?;
    cmd.set_value("", &format!("\"{}\" {}", exe, args))
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// exe 路径由调用方传入（取 current_exe，避免安装目录变化后失效）。
pub fn register(exe: &str) -> Result<(), String> {
    let exe = exe.trim_matches('"');
    if !Path::new(exe).is_file() {
        return Err(format!("可执行文件不存在: {}", exe));
    }
    write_verb(FILE_VERB, "用 Comparer 比较", exe, "--compare \"%1\"")?;
    write_verb(DIR_VERB, "用 Comparer 比较文件夹", exe, "--compare \"%1\"")?;
    write_verb(BG_VERB, "在 Comparer 中打开", exe, "")?;
    Ok(())
}

pub fn unregister() -> Result<(), String> {
    let root = classes();
    for path in [FILE_VERB, DIR_VERB, BG_VERB] {
        // 父键（shell）留着也没事，只删自己的 verb
        match root.delete_subkey_all(path) {
            Ok(_) => {}
            Err(ref e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("删除注册表项失败 {}: {}", path, e)),
        }
    }
    Ok(())
}

pub fn is_registered() -> bool {
    classes()
        .open_subkey_with_flags(FILE_VERB, KEY_READ)
        .and_then(|k| k.get_value::<String, _>(""))
        .map(|v| !v.is_empty())
        .unwrap_or(false)
}

/// 注册表里记录的 exe 路径，用于提示“安装目录变了需要重新注册”。
pub fn registered_exe() -> Option<String> {
    classes()
        .open_subkey_with_flags(FILE_VERB, KEY_READ)
        .and_then(|k| k.get_value::<String, _>(OsStr::new("Icon")))
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "会写入 HKCU，手动执行"]
    fn register_and_unregister_roundtrip() {
        let exe = std::env::current_exe().unwrap();
        register(&exe.to_string_lossy()).unwrap();
        assert!(is_registered());
        unregister().unwrap();
        assert!(!is_registered());
    }
}
