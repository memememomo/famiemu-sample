"""
16KB PRG / 8KB CHR を組み立てる小さなヘルパー（アセンブラなし）。
CPU アドレス $8000〜 は PRG 先頭オフセット 0 からの連続領域にマップされる（NROM）。
"""

from __future__ import annotations

import struct
from typing import Iterable

from asm import CHR_SIZE, PRG_BASE, PRG_SIZE

# iNES ヘッダは asm.py の NROM_HEADER を build.py で使う


def prg_alloc(fill: int = 0xEA) -> bytearray:
    """16KB PRG。未使用領域は既定で NOP ($EA)。"""
    return bytearray([fill & 0xFF] * PRG_SIZE)


def _prg_offset(cpu_addr: int) -> int:
    """16KB NROM: $8000〜$FFFF は 14 ビットでミラー（$C000 系は下位 16KB に折り返す）。"""
    if cpu_addr < PRG_BASE or cpu_addr > 0xFFFF:
        raise ValueError(f"CPU address out of PRG map: {cpu_addr:#x}")
    return (cpu_addr - PRG_BASE) & (PRG_SIZE - 1)


def poke(b: bytearray, cpu_addr: int, data: bytes | Iterable[int]) -> None:
    """cpu_addr（例: 0x8000 または 0xFFFA）から data を書き込む（16KB 内に収まること）。"""
    if not isinstance(data, bytes):
        data = bytes(data)
    lo = _prg_offset(cpu_addr)
    if lo + len(data) > PRG_SIZE:
        raise ValueError(f"poke crosses 16KB bank: {cpu_addr:#x} len={len(data)}")
    b[lo : lo + len(data)] = data


def fill_range(b: bytearray, start_cpu: int, end_cpu: int, value: int = 0xEA) -> None:
    """
    CPU アドレスの半開区間 [start_cpu, end_cpu) を埋める。
    終端が 0x10000 を超える場合やミラーをまたぐ長大な区間には未対応（連続したファイルオフセットのみ）。
    """
    lo = _prg_offset(start_cpu)
    hi = _prg_offset(end_cpu)
    if hi <= lo:
        raise ValueError(f"fill_range empty or wrap: {start_cpu:#x}..{end_cpu:#x}")
    b[lo:hi] = bytes([value & 0xFF]) * (hi - lo)


def fill_file(b: bytearray, start: int, end: int, value: int = 0xEA) -> None:
    """PRG バッファのファイルオフセット半開区間 [start, end) を埋める。"""
    b[start:end] = bytes([value & 0xFF]) * (end - start)


def set_vectors(b: bytearray, *, nmi: int, reset: int, irq_brk: int | None = None) -> None:
    """$FFFA から NMI / Reset / IRQ&BRK（16KB PRG 末尾 6 バイト）。"""
    irq_brk = reset if irq_brk is None else irq_brk
    off = _prg_offset(0xFFFA)
    struct.pack_into("<HHH", b, off, nmi, reset, irq_brk)


def chr_empty_solid() -> bytes:
    """
    タイル 0 = 透明、タイル 1 = 単色 8x8（下位プレーンのみ FF）、残り 8KB は 0。
    jump / read_a / mini_suite と同じ CHR レイアウト。
    """
    c = bytearray(CHR_SIZE)
    c[0x10:0x18] = bytes([0xFF] * 8)
    return bytes(c)


def chr_all_zero() -> bytes:
    """8KB すべて 0（scale 用）。"""
    return bytes(CHR_SIZE)


def hx(s: str) -> bytes:
    """空白・改行を除き、`;` 以降（アセンブラ風コメント）を捨てて 16 進を bytes にする。"""
    parts: list[str] = []
    for line in s.splitlines():
        line = line.split(";", 1)[0]
        parts.extend(line.split())
    return bytes.fromhex("".join(parts))
