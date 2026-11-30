#!/usr/bin/env python3
"""把版本号同步到所有会影响构建产物的文件。

CI 在推送 v* tag 时调用，例如：
    python scripts/sync_version.py 1.0.1

会更新：
    package.json
    src-tauri/tauri.conf.json
    src-tauri/Cargo.toml
    README.md / README_EN.md 中的版本徽章与示例文件名
"""

from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path

SEMVER = re.compile(r"^\d+\.\d+\.\d+(?:[-+][0-9A-Za-z.-]+)?$")


def replace_once(path: Path, pattern: str, replacement: str) -> None:
    text = path.read_text(encoding="utf-8")
    updated, count = re.subn(pattern, replacement, text, count=1, flags=re.MULTILINE)
    if count != 1:
        raise RuntimeError(f"{path} 中没有匹配到版本字段：{pattern}")
    path.write_text(updated, encoding="utf-8")
    print(f"  {path}: 已更新")


def main() -> None:
    parser = argparse.ArgumentParser(description="同步 Comparer 版本号")
    parser.add_argument("version", help="版本号，如 1.0.1；CI 会从 v1.0.1 tag 去掉 v 后传入")
    parser.add_argument("--root", default=str(Path(__file__).resolve().parent.parent))
    args = parser.parse_args()

    version = args.version.strip().lstrip("v")
    if not SEMVER.match(version):
        raise SystemExit(f"版本号不合法：{args.version!r}（期望 1.0.1 这样的语义化版本）")

    root = Path(args.root)
    print(f"同步版本 -> {version}")

    replace_once(root / "package.json", r'"version"\s*:\s*"[^"]+"', f'"version": "{version}"')
    replace_once(
        root / "src-tauri" / "tauri.conf.json",
        r'"version"\s*:\s*"[^"]+"',
        f'"version": "{version}"',
    )
    replace_once(
        root / "src-tauri" / "Cargo.toml",
        r'^version\s*=\s*"[^"]+"',
        f'version = "{version}"',
    )

    badge = re.compile(r"(version-)[0-9A-Za-z.+-]+(-green\.svg)")
    setup_name = re.compile(r"Comparer_Setup_[0-9A-Za-z.+-]+\.exe")
    for name in ("README.md", "README_EN.md"):
        path = root / name
        text = path.read_text(encoding="utf-8")
        text, n1 = badge.subn(rf"\g<1>{version}\g<2>", text)
        text, n2 = setup_name.subn(f"Comparer_Setup_{version}.exe", text)
        path.write_text(text, encoding="utf-8")
        print(f"  {path}: 徽章 {n1} 处，示例文件名 {n2} 处")


if __name__ == "__main__":
    try:
        main()
    except Exception as exc:
        print(f"ERROR: {exc}", file=sys.stderr)
        raise SystemExit(1)
