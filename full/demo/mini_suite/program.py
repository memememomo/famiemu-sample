"""
mini_suite: 背景・スプライト・全ジョイビット・Pulse1・$4015 を一通り使う教材用 ROM。
ロジックのバイト列は長いため、リセットと NMI は検証済みの機械語をそのまま埋め込む。
"""

from __future__ import annotations

from rom_builder import chr_empty_solid, fill_range, hx, poke, prg_alloc, set_vectors

# reset @ $8000（155 バイト）— PPUCTRL=$80（パターン $0000 側の CHR を使用）
_RESET = bytes.fromhex(
    "78d8a2ff9aa9008d00208d0120850085148515208082208082"
    "a93f8d0620a9008d0620a90f8d0720a9168d0720"
    "a93f8d0620a9108d0620a90f8d0720a9268d0720a9008d07208d0720"
    "a9238d0620a9208d0620a220a9018d0720cad0f8"
    "a9218d0620a94a8d0620a9008d0720"
    "a9648d0002a9018d0102a9008d0202a9788d0302"
    "a9028d1440a9308d0040ad1540"
    "a9808d0020a91e8d0120a9408d1740584c0082"
)

# nmi @ $8300（295 バイト）
_NMI = bytes.fromhex(
    "488a489848a9018d1640a9008d1640a208a9008511ad16404a2611cad0f7"
    "a200a9018512a9208d06208a1869688d0620a5112512f004a901d002a9008d07200612e8e008d0de"
    "a514f009c614d005a9308d0040"
    "a5112901f019a5002901d013a99f8d0040a9ab8d0240a9018d0340a90c8514"
    "a5112902f019a5002902d013a99f8d0040a9178d0240a9018d0340a90c8514"
    "a5112904f011a5002904d00bad020218690129038d0202"
    "a5112908f02aa5002908d024a51518690129018515a9218d0620a94a8d0620a515f008a9018d07204cd883a9008d0720"
    "a5112980f00aad0302c9f8b003ee0302"
    "a5112940f00aad0302c9089003ce0302"
    "a5112920f00aad0002c9dcb003ee0002"
    "a5112910f00aad0002c9089003ce0002"
    "a5118500a9028d144068a868aa6840"
)


def build_chr() -> bytes:
    return chr_empty_solid()


def build_prg() -> bytes:
    b = prg_alloc()
    poke(b, 0x8000, _RESET)
    fill_range(b, 0x809B, 0x8200)

    # main @ $8200
    poke(b, 0x8200, hx("4c 00 82"))
    fill_range(b, 0x8203, 0x8280)

    # wait_vbl @ $8280
    poke(b, 0x8280, hx("2c 02 20 10 fb 60"))
    fill_range(b, 0x8286, 0x8300)

    poke(b, 0x8300, _NMI)
    fill_range(b, 0x8427, 0xFFFA)

    set_vectors(b, nmi=0x8300, reset=0x8000)
    return bytes(b)
