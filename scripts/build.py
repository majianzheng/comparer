#!/usr/bin/env python3
"""Comparer 构建脚本（Windows / Linux / macOS 通用）。

默认行为按当前平台选择打包方式：
  - Windows：沿用 packer，产出 Comparer_Setup_*.exe（也可加 --tauri 改用 NSIS）
  - Linux  ：deb + AppImage
  - macOS  ：未签名 .dmg

所有包都会带上 comparer-cli 和 skills/comparer/SKILL.md。

示例：
  python scripts/build.py
  python scripts/build.py --no-package
  python scripts/build.py --no-frontend --tauri --bundles nsis
  python scripts/build.py --target universal-apple-darwin --bundles dmg
  python scripts/build.py --with-runtime            # Windows：内置 WebView2 运行时
"""

from __future__ import annotations

import argparse
import json
import os
import platform
import shutil
import subprocess
import sys
import time
from pathlib import Path

# Windows runner 默认 stdout 是 cp1252，中文日志会直接 UnicodeEncodeError。
# 强制 UTF-8 并把无法编码的字符替换掉，保证 CI 不因日志编码失败。
for _stream in (sys.stdout, sys.stderr):
    try:
        _stream.reconfigure(encoding="utf-8", errors="replace")
    except Exception:
        pass

ROOT = Path(__file__).resolve().parent.parent
TAURI_DIR = ROOT / "src-tauri"
DIST_DIR = ROOT / "dist"
STAGE_DIR = ROOT / "build" / "staging"
IS_WINDOWS = platform.system() == "Windows"
BIN_NAME = "comparer.exe" if IS_WINDOWS else "comparer"
CLI_BIN_NAME = "comparer-cli.exe" if IS_WINDOWS else "comparer-cli"


def fail(message: str) -> "NoReturn":  # type: ignore[name-defined]
    print(f"\nERROR: {message}", file=sys.stderr)
    raise SystemExit(1)


def step(text: str) -> None:
    print(f"\n==> {text}", flush=True)


def run(
    cmd: list[str],
    *,
    cwd: Path = ROOT,
    env: dict[str, str] | None = None,
    log: Path | None = None,
) -> subprocess.CompletedProcess:
    print("  " + " ".join(str(c) for c in cmd), flush=True)
    if log is not None:
        log.parent.mkdir(parents=True, exist_ok=True)
        with log.open("wb") as fh:
            return subprocess.run(cmd, cwd=cwd, env=env, stdout=fh, stderr=subprocess.STDOUT)
    return subprocess.run(cmd, cwd=cwd, env=env)


def checked(
    cmd: list[str],
    *,
    cwd: Path = ROOT,
    env: dict[str, str] | None = None,
    log: Path | None = None,
) -> subprocess.CompletedProcess:
    result = run(cmd, cwd=cwd, env=env, log=log)
    if result.returncode != 0:
        if log is not None and log.exists():
            print("\n--- build log tail ---", file=sys.stderr)
            print("\n".join(log.read_text(errors="replace").splitlines()[-20:]), file=sys.stderr)
        fail(f"{cmd[0]} 退出码 {result.returncode}")
    return result


def version() -> str:
    conf = json.loads((TAURI_DIR / "tauri.conf.json").read_text(encoding="utf-8"))
    return str(conf["version"])


def find_binary(target: str | None) -> Path:
    override = os.environ.get("CARGO_TARGET_DIR")
    base = Path(override) if override else TAURI_DIR / "target"
    candidates = [base / target / "release" / BIN_NAME] if target else []
    candidates.append(base / "release" / BIN_NAME)
    for candidate in candidates:
        if candidate.is_file():
            return candidate
    fail(f"未生成 {candidates[0]}")


def find_cli_binary(target: str | None) -> Path:
    override = os.environ.get("CARGO_TARGET_DIR")
    base = Path(override) if override else TAURI_DIR / "target"
    candidates = [base / target / "release" / CLI_BIN_NAME] if target else []
    candidates.append(base / "release" / CLI_BIN_NAME)
    for candidate in candidates:
        if candidate.is_file():
            return candidate
    fail(f"未生成 {candidates[0]}")


def build_cli(args: argparse.Namespace) -> Path:
    step(f"编译 CLI（{CLI_BIN_NAME}）")
    cmd = ["cargo", "build", "--release", "--bin", "comparer-cli"]
    if args.target:
        cmd += ["--target", args.target]
    checked(cmd, cwd=TAURI_DIR)
    return find_cli_binary(args.target or None)


def tauri_config_override(args: argparse.Namespace, cli_binary: Path) -> str:
    # bundle.resources 的路径相对于 src-tauri/tauri.conf.json 解析。
    try:
        cli_source = cli_binary.relative_to(TAURI_DIR).as_posix()
    except ValueError:
        cli_source = cli_binary.as_posix()
    resources = {
        "../skills/comparer": "skills/comparer",
        cli_source: CLI_BIN_NAME,
    }
    return json.dumps(
        {
            "build": {"beforeBuildCommand": ""},
            "bundle": {"resources": resources},
        },
        ensure_ascii=False,
    )


def verify_embedded(binary: Path) -> str:
    step("校验二进制已内嵌本次前端资源")
    assets = sorted((DIST_DIR / "assets").glob("index-*.js"))
    if not assets:
        fail("dist/assets 下没有 index-*.js")
    name = assets[0].name
    data = binary.read_bytes()
    if name.encode("utf-8") not in data:
        fail(f"二进制内没有 {name}：未内嵌前端。请确认使用 release + custom-protocol 构建。")
    print(f"  已内嵌 {name}（{(binary.stat().st_size / 1024 / 1024):.1f} MB）")
    return name


def package_with_tauri(args: argparse.Namespace, bundles: list[str], conf_json: str) -> None:
    step(f"使用 Tauri CLI 打包（{', '.join(bundles)}）")
    cmd = [
        "node",
        "node_modules/@tauri-apps/cli/tauri.js",
        "build",
        "--features",
        "custom-protocol",
        "--config",
        conf_json,
        "--bundles",
        *bundles,
        "--ci",
    ]
    if args.target:
        cmd += ["--target", args.target]
    checked(cmd)


def package_windows_packer(args: argparse.Namespace, ver: str, binary: Path, cli_binary: Path) -> None:
    step("组装安装目录")
    if STAGE_DIR.exists():
        shutil.rmtree(STAGE_DIR)
    STAGE_DIR.mkdir(parents=True, exist_ok=True)
    shutil.copy2(binary, STAGE_DIR / "comparer.exe")
    shutil.copy2(cli_binary, STAGE_DIR / "comparer-cli.exe")
    skill_src = ROOT / "skills" / "comparer"
    if not skill_src.is_dir():
        fail(f"缺少 skill 目录：{skill_src}")
    shutil.copytree(skill_src, STAGE_DIR / "skills" / "comparer", dirs_exist_ok=True)

    loader = TAURI_DIR / "target" / "release" / "WebView2Loader.dll"
    if not loader.is_file():
        fail(f"缺少 {loader}（检查是否用了 GNU 工具链并完成构建）")
    shutil.copy2(loader, STAGE_DIR / "WebView2Loader.dll")

    if args.with_runtime:
        webview_dir = Path(args.webview2_dir or os.environ.get("WEBVIEW2_DIR", r"D:\soft\webview2"))
        if not (webview_dir / "msedgewebview2.exe").is_file():
            fail(f"未找到 WebView2 固定版运行时：{webview_dir}")
        target = STAGE_DIR / "webview2"
        shutil.copytree(webview_dir, target, dirs_exist_ok=True)
        if not (target / "msedgewebview2.exe").is_file():
            fail("运行时复制不完整：缺少 msedgewebview2.exe")

    readme = [
        f"Comparer {ver}",
        "=================",
        "",
        "comparer.exe          主程序（前端已内嵌，无需额外资源）",
        "comparer-cli.exe      命令行工具（面向脚本 / AI Agent，--help 查看用法）",
        "skills\\comparer\\      Agent Skill（SKILL.md）",
        "WebView2Loader.dll    WebView2 加载器（必须与 exe 同目录，缺失会闪退）",
        "EBWebView\\            WebView2 用户数据目录（首次运行自动创建，随程序目录走）",
        "",
    ]
    if args.with_runtime:
        readme += ["webview2\\             WebView2 固定版运行时（随包分发）", ""]
    readme += [
        "Windows 10 1803 及以上 / Windows 11 已内置 WebView2 运行时，无需额外安装。",
        "卸载请使用「设置 -> 应用」中的 Comparer 条目，或用安装目录下的 uninstall.exe。",
    ]
    (STAGE_DIR / "README.txt").write_text("\n".join(readme), encoding="utf-8")

    packer = shutil.which("packer.exe") or shutil.which("packer")
    if not packer:
        fail("未找到 packer；安装 packer 或改用 --tauri 走 NSIS 打包")
    suffix = "_bundled" if args.with_runtime else ""
    setup = DIST_DIR / f"Comparer_Setup_{ver}{suffix}.exe"
    if setup.exists():
        setup.unlink()
    logo = TAURI_DIR / "icons" / "128x128.png"
    if not logo.is_file():
        fail(f"缺少安装包图标 {logo}")
    packer_args = [
        packer,
        "--input", str(STAGE_DIR),
        "--output", str(setup),
        "--name", "Comparer",
        "--version", ver,
        "--publisher", "Comparer",
        "--exe", "comparer.exe",
        "--logo", str(logo),
        "--exclude", "*.pdb",
        "--exclude", "*.bak",
    ]
    if args.with_runtime:
        packer_args += ["--script-install-end", str(ROOT / "scripts" / "webview2-acl.ps1")]
    log = ROOT / "build" / "packer.log"
    step("生成安装包（packer，日志见 build/packer.log）")
    result = run(packer_args, log=log)
    if result.returncode != 0:
        print("  首次打包失败，重试一次…", flush=True)
        time.sleep(0.8)
        result = run(packer_args, log=log)
    if result.returncode != 0 or not setup.is_file():
        print("\n--- packer log tail ---", file=sys.stderr)
        print("\n".join(log.read_text(errors="replace").splitlines()[-20:]), file=sys.stderr)
        fail("packer 打包失败")
    print(f"  安装包: {setup} ({setup.stat().st_size / 1024 / 1024:.1f} MB)")
    print(f"  安装目录: {STAGE_DIR}")


def main() -> None:
    parser = argparse.ArgumentParser(description="Comparer 跨平台构建脚本")
    parser.add_argument("--no-frontend", action="store_true", help="跳过 vite 构建（需要已有 dist）")
    parser.add_argument("--no-package", action="store_true", help="只编译二进制，不打包")
    parser.add_argument("--tauri", action="store_true", help="强制使用 Tauri CLI 打包（Windows 默认 packer）")
    parser.add_argument("--with-runtime", action="store_true", help="Windows：随包 WebView2 运行时")
    parser.add_argument("--webview2-dir", default="", help="WebView2 固定版运行时目录")
    parser.add_argument("--keep-staging", action="store_true", help="保留 staging 目录（默认保留）")
    parser.add_argument("--target", default="", help="Rust target triple（如 universal-apple-darwin）")
    parser.add_argument(
        "--bundles",
        nargs="+",
        default=[],
        help="Tauri 打包类型，如 dmg / deb / msi",
    )
    args = parser.parse_args()

    started = time.time()
    print(f"Comparer 构建 · {platform.system()} {platform.machine()}")
    for tool in ("cargo", "node"):
        if shutil.which(tool) is None:
            fail(f"未找到 {tool}，请确认已加入 PATH")
    ver = version()
    print(f"  版本: {ver}")

    step("构建前端（vite）")
    if args.no_frontend:
        if not (DIST_DIR / "index.html").is_file():
            fail("dist/index.html 不存在，不能跳过前端构建")
        print("  已跳过")
    else:
        checked(["node", "node_modules/vite/bin/vite.js", "build"])
        if not (DIST_DIR / "index.html").is_file():
            fail("vite 构建后没有 dist/index.html")

    if args.no_package:
        step("编译 Rust（release + custom-protocol）")
        cmd = ["cargo", "build", "--release", "--features", "custom-protocol"]
        if args.target:
            cmd += ["--target", args.target]
        checked(cmd, cwd=TAURI_DIR)
        binary = find_binary(args.target or None)
        verify_embedded(binary)
        cli_binary = build_cli(args)
        print(f"\n完成 · 产物: {binary}, {cli_binary} · {time.time() - started:.1f}s")
        return

    # 先构建 CLI，Tauri bundle.resources 需要把它和 skill 一起打进安装包
    cli_binary = build_cli(args)
    conf_json = tauri_config_override(args, cli_binary)

    if IS_WINDOWS and not args.tauri:
        step("编译 Rust（release + custom-protocol）")
        checked(["cargo", "build", "--release", "--features", "custom-protocol"], cwd=TAURI_DIR)
        binary = find_binary(None)
        verify_embedded(binary)
        package_windows_packer(args, ver, binary, cli_binary)
    else:
        if not IS_WINDOWS and args.with_runtime:
            print("  提示：--with-runtime 仅 Windows 有效，已忽略", file=sys.stderr)
        bundles = args.bundles or (
            ["dmg"] if platform.system() == "Darwin" else ["deb"]
        )
        package_with_tauri(args, bundles, conf_json)

    print(f"\n完成 · {time.time() - started:.1f}s")


if __name__ == "__main__":
    main()
