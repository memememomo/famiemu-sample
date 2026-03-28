"""iNES NROM 定数（demo/build.py / rom_builder.py 用）。"""

NROM_HEADER = b"NES\x1a" + bytes([1, 1, 0, 0]) + bytes(8)

PRG_SIZE = 16 * 1024
CHR_SIZE = 8 * 1024

PRG_BASE = 0x8000
