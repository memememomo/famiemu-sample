"""
scale デモ: Pulse1 で C4-D4-E4-F4-G4-A4-B4-C5 を順に鳴らす最小 ROM。

メモリの使い方（ZP）
--------------------
- $00: 現在のノート index（0..7）
- $01: 次のノートへ切り替えるまでのフレームカウンタ

ノートテーブルの配置
--------------------
- $8200..$8207: 8 音分の timer 下位 8bit（$4002 に書く）
- $8208..$820F: 8 音分の timer 上位 3bit（$4003 の bit0-2 に書く）

Pulse の周波数式（mini と同じ）
-----------------------------
f = CPU_HZ / (16 * (t + 1))   （CPU_HZ ≈ 1_789_773）
t = round(CPU_HZ / (16 * f) - 1)

このファイルは Python でロジックを書くのではなく、機械語バイト列を ROM に配置する。
`hx()` は `;` 以降をコメントとして捨てるので、16進行の右側に説明を書ける。
"""

from __future__ import annotations

from rom_builder import chr_all_zero, fill_range, hx, poke, prg_alloc, set_vectors


def build_chr() -> bytes:
    """背景表示は使わないので 8KB 全ゼロ CHR を返す。"""
    return chr_all_zero()


def build_prg() -> bytes:
    """16KB PRG を構築し、NMI/Reset ベクタを末尾に設定する。"""
    b = prg_alloc()

    # --- reset @ $8000 ---
    # CPU/PPU 初期化、APU Pulse1 設定、NMI 有効化、APU frame IRQ 抑止、CLI して main へ。
    # 「音を出せる状態」にする箇所はここ（$4000 で音色/音量、$4015 で Pulse1 有効化）。
    poke(
        b,
        0x8000,
        hx(
            """
        78 d8 a2 ff 9a              ; SEI / CLD / LDX #$FF / TXS
        a9 00 8d 00 20 8d 01 20     ; LDA #$00 / STA $2000 / STA $2001（描画オフ）
        85 00 85 01                 ; STA $00 / STA $01（index, counter を 0）
        20 80 80 20 80 80           ; JSR $8080 / JSR $8080（wait_vbl を 2 回）
        a9 9f 8d 00 40              ; LDA #$9F / STA $4000（duty=50%, const volume=15）← 音色/音量の設定
        a9 00 8d 02 40 8d 03 40     ; LDA #$00 / STA $4002 / STA $4003（timer 初期値）
        a9 01 8d 15 40              ; LDA #$01 / STA $4015（Pulse1 有効）← ここで発音可能になる
        a9 80 8d 00 20              ; LDA #$80 / STA $2000（NMI 有効）
        a9 40 8d 17 40              ; LDA #$40 / STA $4017（frame IRQ inhibit）
        58 4c 50 80                 ; CLI / JMP $8050
        """
        ),
    )

    # main @ $8050: 無限ループ。毎フレーム処理は NMI 側で行う。
    fill_range(b, 0x8033, 0x8050)
    poke(b, 0x8050, hx("4c 50 80 ; JMP $8050"))

    # wait_vbl @ $8080: $2002 の bit7(VBlank) が立つまで待って RTS。
    fill_range(b, 0x8053, 0x8080)
    poke(
        b,
        0x8080,
        hx(
            """
        2c 02 20                    ; BIT $2002（PPUSTATUS）
        10 fb                       ; BPL $8080（N=0 の間ループ）
        60                          ; RTS（戻る）
        """
        ),
    )
    fill_range(b, 0x8086, 0x8100)

    # --- nmi @ $8100 ---
    # 毎フレーム:
    # 1) counter($01) が 0 なら次ノートへ切替
    # 2) index($00) に対応する lo/hi timer を $4002/$4003 へ書く
    # 3) counter を 0x12(18フレーム) に再設定、index を +1 して 0..7 で循環
    # 実際の音程（ドレミ…）を決めている本体は 2) の $4002/$4003 書き込み。
    #
    # もう少し具体的な流れ:
    # - フレーム開始: LDA $01
    #   - $01 != 0 なら DEC $01 して終了（同じ音を維持）
    #   - $01 == 0 ならノート切替へ進む
    # - ノート切替:
    #   - X = $00（0..7）
    #   - $8200+X -> $4002（timer 下位）
    #   - $8208+X -> $4003（timer 上位3bit。書き込みで位相もリセット）
    # - 切替後:
    #   - $01 = $12（18フレーム待つ）
    #   - $00 = ($00 + 1) & 7（次のノートへ。8音でループ）
    poke(
        b,
        0x8100,
        hx(
            """
        48 8a 48 98 48              ; PHA / TXA / PHA / TYA / PHA（A,X,Y 退避）
        a5 01 f0 05 c6 01 4c 26 81  ; LDA $01 / BEQ +5 / DEC $01 / JMP $8126
        a6 00                       ; LDX $00（ノート index）
        bd 00 82 8d 02 40           ; LDA $8200,X / STA $4002（timer lo）← 音程を決める値
        bd 08 82 8d 03 40           ; LDA $8208,X / STA $4003（timer hi, 位相リセット）← 音程を決める値
        a9 12 85 01                 ; LDA #$12 / STA $01（18フレーム待ち）
        e8 8a 29 07 85 00           ; INX / TXA / AND #$07 / STA $00（0..7循環）
        68 a8 68 aa 68 40           ; PLA / TAY / PLA / TAX / PLA / RTI
        """
        ),
    )

    fill_range(b, 0x812C, 0x8200)
    # C4 D4 E4 F4 G4 A4 B4 C5（A=440Hz 基準の平均律）。各 t を上式で算出。
    # lo 行: t の下位 8bit、hi 行: (t >> 8) & 7（$4003 の bit0-2）
    poke(
        b,
        0x8200,
        hx(
            """
        ab 7c 52 3f 1c fd e1 d5     ; lo: C4 D4 E4 F4 G4 A4 B4 C5
        01 01 01 01 01 00 00 00     ; hi: 同順（(t>>8)&7）
        """
        ),
    )

    fill_range(b, 0x8210, 0xFFFA)
    set_vectors(b, nmi=0x8100, reset=0x8000)
    return bytes(b)
