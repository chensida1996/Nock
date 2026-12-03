#!/usr/bin/env python3
"""把 Nock 的简体中文汉化迁移到上游新版本。

背景
----
本仓库的汉化是直接改在源码里的（不是运行时语言包），上游一发新版就要把中文
文案重新落进新源码。这个脚本把「汉化基线版本 -> 本仓库汉化版本」的逐块差异存成
zh-cn-mapping.json，之后对新版本源码做同样替换，并列出需要人工确认的地方。

用法
----
1) 生成/刷新映射（源目录=汉化基线原版，目标目录=本仓库汉化源码）：

     python tools/zh_cn_relocalize.py build \
         --base  /path/to/nock-v0.13.0 \
         --local /path/to/Nock-zh \
         --out   zh-cn-mapping.json

2) 把汉化迁移到上游新版本：

     python tools/zh_cn_relocalize.py apply \
         --mapping zh-cn-mapping.json \
         --target  /path/to/nock-v0.14.0 \
         --report  relocalize-report.txt

   apply 会就地改写 --target 里的文件，并把「未能自动替换的块」写进报告。
   报告为空即表示全部替换成功；否则需要手工把剩下的中文补进去。

注意
----
* 映射以「整块行替换」为单位，比逐行 sed 更能容忍周围代码变化；
* 只处理 FILES 里列出的源码文件；
* apply 不会碰 .html/.md/测试数据等非界面文件。
"""

from __future__ import annotations

import argparse
import difflib
import json
import re
import sys
from pathlib import Path

# 汉化涉及的文件（相对仓库根）。新增汉化点时记得加进来。
FILES = [
    "build.rs",
    "src/app.rs",
    "src/bar.rs",
    "src/buddy.rs",
    "src/game.rs",
    "src/games.rs",
    "src/gfx_win.rs",
    "src/pop.rs",
    "src/scene.rs",
    "src/sys.rs",
    "src/ui.rs",
    "src/win_main.rs",
]


def read_lines(path: Path) -> list[str]:
    with path.open("r", encoding="utf-8", newline="") as f:
        return norm(f.read()).splitlines(keepends=True)


def norm(text: str) -> str:
    """统一成 LF：仓库里存的是 LF，Windows 工作区可能是 CRLF。"""
    return text.replace("\r\n", "\n")


def upstream_version(base_dir: Path, local_dir: Path | None = None) -> str:
    cargo = base_dir / "Cargo.toml"
    if cargo.exists():
        m = re.search(r'^version\s*=\s*"([^"]+)"', cargo.read_text(encoding="utf-8"), re.M)
        if m:
            return "v" + m.group(1)
    if local_dir is not None:
        pin = local_dir / ".upstream-base"
        if pin.exists():
            return pin.read_text(encoding="utf-8").strip()
    return "unknown"


def build_mapping(base_dir: Path, local_dir: Path) -> dict:
    files: dict[str, list[dict]] = {}
    for rel in FILES:
        base_path = base_dir / rel
        local_path = local_dir / rel
        if not base_path.exists() or not local_path.exists():
            print(f"skip {rel}: missing base or localized file", file=sys.stderr)
            continue
        old = read_lines(base_path)
        new = read_lines(local_path)
        matcher = difflib.SequenceMatcher(a=old, b=new, autojunk=False)
        blocks = []
        for tag, i1, i2, j1, j2 in matcher.get_opcodes():
            if tag == "equal":
                continue
            block = {
                "old": old[i1:i2],
                "new": new[j1:j2],
                "hint_line": i1 + 1,
            }
            if not block["old"]:
                # 纯新增：没有可匹配的旧文本，用前一行当锚点
                block["insert_after"] = old[i1 - 1] if i1 > 0 else None
            blocks.append(block)
        files[rel] = blocks
        print(f"{rel}: {len(blocks)} blocks")
    return {"source_version": upstream_version(base_dir, local_dir), "files": files}


def apply_mapping(mapping: dict, target_dir: Path, report_path: Path) -> int:
    report: list[str] = []
    total_ok = 0
    total_miss = 0
    for rel, blocks in mapping["files"].items():
        path = target_dir / rel
        if not path.exists():
            report.append(f"[missing file] {rel}: not present in the new version")
            continue
        text = norm(path.read_text(encoding="utf-8"))
        for block in blocks:
            old = "".join(block["old"])
            new = "".join(block["new"])
            if not old:
                anchor = block.get("insert_after")
                if anchor and anchor in text:
                    text = text.replace(anchor, anchor + new, 1)
                    total_ok += 1
                else:
                    total_miss += 1
                    report.append(
                        f"[no anchor] {rel} near base line {block['hint_line']}\n"
                        f"  chinese to insert: {new[:160]!r}\n"
                    )
                continue
            if old in text:
                text = text.replace(old, new, 1)
                total_ok += 1
            else:
                total_miss += 1
                report.append(
                    f"[no match] {rel} near base line {block['hint_line']}\n"
                    f"  expected: {old[:160]!r}\n"
                    f"  chinese : {new[:160]!r}\n"
                )
        with path.open("w", encoding="utf-8", newline="") as f:
            f.write(text)
        print(f"{rel}: done")
    report_path.write_text("\n".join(report) if report else "", encoding="utf-8")
    print(f"\nreplaced {total_ok} blocks, {total_miss} unmatched -> {report_path}")
    return 0 if total_miss == 0 else 1


def main() -> int:
    ap = argparse.ArgumentParser(description="Nock 简体中文汉化迁移工具")
    sub = ap.add_subparsers(dest="cmd", required=True)

    b = sub.add_parser("build", help="从 基线原版 / 本仓库汉化源码 生成映射")
    b.add_argument("--base", required=True, type=Path)
    b.add_argument("--local", required=True, type=Path)
    b.add_argument("--out", required=True, type=Path)

    a = sub.add_parser("apply", help="把映射应用到上游新版本源码")
    a.add_argument("--mapping", required=True, type=Path)
    a.add_argument("--target", required=True, type=Path)
    a.add_argument("--report", required=True, type=Path)

    args = ap.parse_args()
    if args.cmd == "build":
        mapping = build_mapping(args.base, args.local)
        args.out.write_text(
            json.dumps(mapping, ensure_ascii=False, indent=1) + "\n", encoding="utf-8"
        )
        print(f"mapping written to {args.out}")
        return 0
    mapping = json.loads(args.mapping.read_text(encoding="utf-8"))
    return apply_mapping(mapping, args.target, args.report)


if __name__ == "__main__":
    raise SystemExit(main())