#!/usr/bin/env python3
"""
各デモの program.py（Python で書いた PRG/CHR 生成）から .nes をビルドする。

  リポジトリルート: python3 demo/build.py [jump|read_a|scale|mini_suite|all]
  demo 内:         python3 build.py all
  任意ディレクトリ: python3 demo/build.py path/to/mydir（program.py が必要）
"""

from __future__ import annotations

import argparse
import importlib.util
import sys
from pathlib import Path

DEMO_ROOT = Path(__file__).resolve().parent
sys.path.insert(0, str(DEMO_ROOT))

from asm import CHR_SIZE, NROM_HEADER, PRG_SIZE

DEMOS = ("jump", "read_a", "scale", "mini_suite")


def _load_program_module(program_path: Path, mod_name: str):
    spec = importlib.util.spec_from_file_location(mod_name, program_path)
    if spec is None or spec.loader is None:
        raise SystemExit(f"program.py を読み込めません: {program_path}")
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def build(name: str) -> Path:
    candidate = Path(name)
    if candidate.is_absolute() or (
        name not in DEMOS and (candidate.is_dir() or "/" in name or "\\" in name)
    ):
        demo_dir = candidate.resolve()
        out_stem = demo_dir.name
    elif name in DEMOS:
        demo_dir = DEMO_ROOT / name
        out_stem = name
    else:
        raise SystemExit(
            f"不明なデモ: {name}（候補: {', '.join(DEMOS)}, all、またはディレクトリパス）"
        )

    program_path = demo_dir / "program.py"
    if not program_path.is_file():
        raise SystemExit(f"見つかりません: {program_path}")

    mod = _load_program_module(program_path, f"demo_{out_stem}_program")
    if not hasattr(mod, "build_prg") or not hasattr(mod, "build_chr"):
        raise SystemExit(f"{program_path}: build_prg() と build_chr() を定義してください")

    prg = mod.build_prg()
    chr_rom = mod.build_chr()
    if len(prg) != PRG_SIZE:
        raise SystemExit(f"build_prg(): {PRG_SIZE} バイトである必要があります（実際 {len(prg)}）")
    if len(chr_rom) != CHR_SIZE:
        raise SystemExit(f"build_chr(): {CHR_SIZE} バイトである必要があります（実際 {len(chr_rom)}）")

    out_path = demo_dir / f"{out_stem}.nes"
    out_path.write_bytes(NROM_HEADER + prg + chr_rom)
    print(f"Wrote {out_path}")
    return out_path


def main() -> None:
    ap = argparse.ArgumentParser(description="各デモの program.py から iNES を出力")
    ap.add_argument(
        "targets",
        nargs="*",
        default=["all"],
        help="デモ名（複数可）または all（既定）",
    )
    args = ap.parse_args()
    targets = list(args.targets)
    if targets == ["all"]:
        targets = list(DEMOS)
    for t in targets:
        build(t)


if __name__ == "__main__":
    main()
