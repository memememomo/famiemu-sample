"""
ジャンプデモ（NROM）
背景に 1 タイルのキャラ。A または 上キーでジャンプ。

ZP: $00 Y 座標, $01 前フレーム Y, $02 速度, $03 ジャンプ中, $04 ジョイ読み取り
"""

from __future__ import annotations

from rom_builder import (
    chr_empty_solid,
    fill_range,
    hx,
    poke,
    prg_alloc,
    set_vectors,
)


def build_chr() -> bytes:
    return chr_empty_solid()


def build_prg() -> bytes:
    b = prg_alloc()

    # --- reset @ $8000 ---
    poke(
        b,
        0x8000,
        hx(
            """
        78 d8                    ; SEI / CLD
        a2 ff 9a                 ; LDX #$FF / TXS
        a9 00 85 00 85 01 85 02 85 03
                                 ; ZP 初期化
        20 80 80 20 80 80        ; JSR wait_vbl ×2（$8080）
        a9 80 8d 00 20           ; PPUCTRL ($80: NMI + パターン $0000)
        a9 1e 8d 01 20           ; PPUMASK（背景表示）
        a9 3f 8d 06 20 a9 00 8d 06 20
                                 ; PPUADDR $3F00
        a9 0f 8d 07 20 a9 16 8d 07 20
                                 ; パレット
        a9 0e 85 00 85 01        ; 地面 Y=14
        a9 40 8d 17 40           ; APU $4017: フレーム IRQ 禁止（フル版 famiemu 用）
        58                       ; CLI
        4c 5e 80                 ; JMP main
        """
        ),
    )

    # --- main @ $805E ---
    # JMP main（無限ループ）
    poke(b, 0x805E, hx("4c 5e 80"))

    fill_range(b, 0x8061, 0x8080)

    # --- wait_vbl @ $8080 ---
    # BIT $2002 / BPL *-5 / RTS
    poke(b, 0x8080, hx("2c 02 20 10 fb 60"))

    fill_range(b, 0x8086, 0x8100)

    # --- nmi @ $8100（ジョイ → ジャンプ物理 → ネームテーブル更新）---
    poke(
        b,
        0x8100,
        hx(
            """
        48 8a 48 98 48           ; PHA TXA PHA TYA PHA
        a9 00 85 04
        a9 01 8d 16 40 a9 00 8d 16 40
                                 ; ジョイストローブ
        a2 08                    ; LDX #8
        ad 16 40 4a 26 04 ca d0 f7
                                 ; joy_loop: LDA $4016 / LSR / ROL $04 / DEX BNE
        a5 04 29 88 f0 0c        ; A|Up チェック
        a5 03 d0 08
        a9 fc 85 02 a9 01 85 03  ; ジャンプ開始
        a5 03 f0 1c
        a5 00 65 02 85 00        ; Y += vel（CLC なし）
        a5 02 69 01 85 02        ; vel += 1
        a5 00 c9 0e 90 0a
        a9 0e 85 00 a9 00 85 02 85 03
                                 ; 着地
        a5 00 85 01              ; prev_y = y
        a9 20 8d 06 20 a5 01 0a 0a 0a 0a 0a 69 0a 8d 06 20
        a9 00 8d 07 20           ; 前位置をタイル 0 で消す
        a9 20 8d 06 20 a5 00 0a 0a 0a 0a 0a 69 0a 8d 06 20
        a9 01 8d 07 20           ; 現在位置にタイル 1
        68 a8 68 aa 68 40        ; PLA TAY PLA TAX PLA RTI
        """
        ),
    )

    fill_range(b, 0x8186, 0xFFFA)  # NOP 埋め（割り込みベクタ手前まで）
    set_vectors(b, nmi=0x8100, reset=0x8000)
    return bytes(b)
