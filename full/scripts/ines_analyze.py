#!/usr/bin/env python3
"""
iNES / 拡張 iNES ヘッダーを解析し、ROM 構成と famiemu との相性目安を表示する。

Usage:
  python3 scripts/ines_analyze.py path/to/game.nes
  python3 scripts/ines_analyze.py path/to/game.nes --json
"""

from __future__ import annotations

import argparse
import hashlib
import json
import sys
from dataclasses import asdict, dataclass
from pathlib import Path

SUPPORTED_MAPPERS = {
    0: "NROM",
    1: "MMC1",
    2: "UxROM",
    3: "CNROM",
    4: "MMC3",
}


@dataclass
class InesReport:
    path: str
    file_size: int
    sha256: str
    nes_magic_ok: bool
    format_name: str
    prg_banks_16k: int
    chr_banks_8k: int
    flags6: int
    flags7: int
    flags8: int
    flags9: int
    mapper: int
    mapper_name: str | None
    mapper_supported_by_famiemu: bool
    mirroring_from_header: str | None
    has_battery: bool
    has_trainer: bool
    vs_unisystem: bool
    playchoice_10: bool
    prg_rom_size: int
    chr_rom_size: int
    chr_is_ram: bool
    data_offset_after_header: int
    expected_min_size: int
    truncated: bool
    extra_bytes_after_rom: int
    famiemu_notes: list[str]


def _u8(b: bytes, i: int) -> int:
    return b[i]


def parse_ines(path: Path) -> InesReport:
    raw = path.read_bytes()
    h = hashlib.sha256(raw).hexdigest()
    notes: list[str] = []

    if len(raw) < 16:
        return InesReport(
            path=str(path),
            file_size=len(raw),
            sha256=h,
            nes_magic_ok=False,
            format_name="(too small)",
            prg_banks_16k=0,
            chr_banks_8k=0,
            flags6=0,
            flags7=0,
            flags8=0,
            flags9=0,
            mapper=0,
            mapper_name=None,
            mapper_supported_by_famiemu=False,
            mirroring_from_header=None,
            has_battery=False,
            has_trainer=False,
            vs_unisystem=False,
            playchoice_10=False,
            prg_rom_size=0,
            chr_rom_size=0,
            chr_is_ram=True,
            data_offset_after_header=16,
            expected_min_size=16,
            truncated=True,
            extra_bytes_after_rom=0,
            famiemu_notes=["16 バイト未満で iNES ではない"],
        )

    magic_ok = raw[0:4] == b"NES\x1A"
    prg_banks = _u8(raw, 4)
    chr_banks = _u8(raw, 5)
    flags6 = _u8(raw, 6)
    flags7 = _u8(raw, 7)
    flags8 = _u8(raw, 8)
    flags9 = _u8(raw, 9)

    nes20 = (flags7 & 0x0C) == 0x08
    if nes20:
        mapper_lo = flags6 >> 4
        mapper_hi = flags7 & 0x0F
        mapper = mapper_lo | (mapper_hi << 4)
        # NES 2.0 は下位ニブルだけでは足りないが、ざっくり flags7 の上位と flags8 を参照する ROM もある。
        # ここでは互換性のある範囲で flags8 の mapper 拡張 bit を取り込む（簡易）。
        mapper |= (flags8 & 0x0F) << 8
        fmt = "iNES 2.0 (approx)"
        mirroring = None  # NES2.0 は TV system などが別。ここでは省略。
    else:
        mapper = (flags6 >> 4) | (flags7 & 0xF0)
        fmt = "iNES 1.0"
        mirroring = "vertical" if (flags6 & 0x01) else "horizontal"

    has_battery = (flags6 & 0x02) != 0
    has_trainer = (flags6 & 0x04) != 0
    mirroring_four_screen = (flags6 & 0x08) != 0
    vs_unisystem = (flags7 & 0x01) != 0
    playchoice_10 = (flags7 & 0x02) != 0

    prg_size = prg_banks * 16 * 1024
    chr_size = chr_banks * 8 * 1024
    chr_is_ram = chr_banks == 0

    offset = 16
    if has_trainer:
        offset += 512

    expected = offset + prg_size + (0 if chr_is_ram else chr_size)
    truncated = len(raw) < expected
    extra = len(raw) - expected if not truncated else 0

    m_name = None
    if mapper < 256 and mapper in SUPPORTED_MAPPERS:
        m_name = SUPPORTED_MAPPERS[mapper]
    supported = mapper in SUPPORTED_MAPPERS

    if not magic_ok:
        notes.append("先頭4バイトが NES\\x1a ではない")
    if mirroring_four_screen and mirroring is not None:
        notes.append("flags6 bit3: 4スクリーンミラーリング指定（famiemu は PPU で近似）")
    if vs_unisystem:
        notes.append("VS Unisystem フラグ付き（未サポートの可能性）")
    if playchoice_10:
        notes.append("PlayChoice-10 フラグ付き（未サポートの可能性）")
    if truncated:
        chr_desc = "0 (8KiB CHR RAM)" if chr_is_ram else str(chr_size)
        notes.append(
            f"データ不足: ファイル {len(raw)} バイト < 期待最小 {expected} バイト（PRG {prg_size} + CHR {chr_desc} + オフセット {offset}）"
        )
    if extra > 0:
        notes.append(f"期待サイズより {extra} バイト多い（他フォーマット混在やパディングの可能性）")

    if "rockman" in path.name.lower() or "mega" in path.name.lower():
        if mapper == 0 and prg_banks == 1 and len(raw) < 100_000:
            notes.append(
                "商業版 ロックマン2 は通常 MMC3(mapper 4)、PRG 128KiB 前後 + CHR 128KiB 前後。"
                "このファイルはサイズ・マッパーが一致せず、別物・欠損コピーの可能性が高い。"
            )

    if supported:
        notes.append("famiemu: マッパー番号はサポート一覧に含まれる")
    else:
        notes.append(
            f"famiemu: マッパー {mapper} は未サポート（0,1,2,3,4 のみ）"
        )

    notes.append(
        "README 記載: PPU/APU は商用ROM向けに未完成。仮にヘッダが正しくても描画・音・タイミングで破綻し得る"
    )

    return InesReport(
        path=str(path),
        file_size=len(raw),
        sha256=h,
        nes_magic_ok=magic_ok,
        format_name=fmt,
        prg_banks_16k=prg_banks,
        chr_banks_8k=chr_banks,
        flags6=flags6,
        flags7=flags7,
        flags8=flags8,
        flags9=flags9,
        mapper=mapper,
        mapper_name=m_name,
        mapper_supported_by_famiemu=supported,
        mirroring_from_header=mirroring,
        has_battery=has_battery,
        has_trainer=has_trainer,
        vs_unisystem=vs_unisystem,
        playchoice_10=playchoice_10,
        prg_rom_size=prg_size,
        chr_rom_size=chr_size,
        chr_is_ram=chr_is_ram,
        data_offset_after_header=offset,
        expected_min_size=expected,
        truncated=truncated,
        extra_bytes_after_rom=extra,
        famiemu_notes=notes,
    )


def main() -> int:
    ap = argparse.ArgumentParser(description="Analyze an iNES ROM file")
    ap.add_argument("path", type=Path)
    ap.add_argument("--json", action="store_true")
    args = ap.parse_args()

    if not args.path.is_file():
        print(f"not a file: {args.path}", file=sys.stderr)
        return 1

    rep = parse_ines(args.path)
    if args.json:
        d = asdict(rep)
        print(json.dumps(d, ensure_ascii=False, indent=2))
        return 0

    print(f"path: {rep.path}")
    print(f"size: {rep.file_size} bytes")
    print(f"sha256: {rep.sha256}")
    print(f"magic NES\\x1a: {rep.nes_magic_ok}")
    print(f"format: {rep.format_name}")
    print(
        f"PRG: {rep.prg_banks_16k} x 16KiB = {rep.prg_rom_size} bytes | "
        f"CHR: {rep.chr_banks_8k} x 8KiB = {rep.chr_rom_size} bytes "
        f"({'CHR RAM 8KiB' if rep.chr_is_ram else 'CHR ROM'})"
    )
    print(f"flags6..9: {rep.flags6:02X} {rep.flags7:02X} {rep.flags8:02X} {rep.flags9:02X}")
    print(f"mapper: {rep.mapper} ({rep.mapper_name or 'unknown'}) famiemu_supported={rep.mapper_supported_by_famiemu}")
    if rep.mirroring_from_header:
        print(f"mirroring (iNES1): {rep.mirroring_from_header}")
    print(f"battery={rep.has_battery} trainer={rep.has_trainer}")
    print(f"data starts at file offset {rep.data_offset_after_header}, expected_min_size={rep.expected_min_size}")
    print(f"truncated={rep.truncated} extra_after={rep.extra_bytes_after_rom}")
    print("--- famiemu / compatibility notes ---")
    for line in rep.famiemu_notes:
        print(f"- {line}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
