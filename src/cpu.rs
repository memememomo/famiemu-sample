//! ステップ03: CPU の最小実装（6502 主要命令）
//!
//! 6502 はレジスタが少ない 8 ビット CPU。A/X/Y の 3 本の汎用レジスタと
//! スタックポインタ (SP)・プログラムカウンタ (PC)・ステータスフラグ (P) を持つ。

use crate::bus::Bus;

// ── ステータスフラグ (P レジスタの各ビット) ──────────────────────────────
const FLAG_C: u8 = 0b0000_0001; // Carry: 加減算の桁あふれ
const FLAG_Z: u8 = 0b0000_0010; // Zero: 演算結果が 0
const FLAG_I: u8 = 0b0000_0100; // Interrupt disable: IRQ 禁止
const FLAG_B: u8 = 0b0001_0000; // Break: BRK 命令によるソフト割り込み
const FLAG_U: u8 = 0b0010_0000; // Unused: 常に 1（ハード的に固定）
const FLAG_V: u8 = 0b0100_0000; // oVerflow: 符号付き演算のオーバーフロー
const FLAG_N: u8 = 0b1000_0000; // Negative: 演算結果の最上位ビット

// ── アドレッシングモード ──────────────────────────────────────────────────
/// オペランドの取得方法を表す列挙型。
/// 6502 は命令ごとに異なるアドレッシングモードを持ち、
/// オペコードの 1 バイト目でモードが決まる。
#[derive(Clone, Copy)]
enum AddrMode {
    Imm,   // 即値: 次の 1 バイトがそのまま値  例) LDA #$10
    Zp,    // ゼロページ: アドレス $00xx を 1 バイトで指定
    ZpX,   // ゼロページ X インデックス: $00(zp + X)
    ZpY,   // ゼロページ Y インデックス: $00(zp + Y)
    Abs,   // 絶対: 次の 2 バイトが 16 ビットアドレス
    AbsX,  // 絶対 X インデックス: addr + X
    AbsY,  // 絶対 Y インデックス: addr + Y
    Ind,   // 間接: JMP ($xxxx) 専用
    IndX,  // (zp,X): ゼロページを X でずらしたアドレスが指すアドレス
    IndY,  // (zp),Y: ゼロページのアドレスに Y を加えたアドレス
}

// ── CPU 本体 ──────────────────────────────────────────────────────────────
pub struct Cpu {
    pub a: u8,      // アキュムレーター: 演算の主役
    pub x: u8,      // X インデックスレジスタ: ループカウンタや間接アドレスに使う
    pub y: u8,      // Y インデックスレジスタ: 同上
    pub sp: u8,     // スタックポインタ: $0100〜$01FF 内のオフセット（下方向に伸びる）
    pub pc: u16,    // プログラムカウンタ: 次に実行する命令のアドレス
    pub p: u8,      // ステータスフラグ (FLAG_* の OR)
    pub bus: Bus,   // メモリバス（RAM / ROM / PPU / APU へのアクセス口）
    pub cycles: u64, // 累積 CPU サイクル数（タイミング計測用）
}

impl Cpu {
    pub fn new(bus: Bus) -> Self {
        let mut cpu = Self {
            a: 0,              // 電源投入時は不定だが 0 で初期化
            x: 0,
            y: 0,
            sp: 0xFD,          // リセット後の SP は $FD（割り込みベクタ読み取りで 3 回 push された後の値）
            pc: 0,             // reset() で $FFFC のリセットベクタを読んで上書きされる
            p: FLAG_U | FLAG_I, // U は常に 1、I はリセット直後に割り込みを禁止するため 1
            bus,
            cycles: 0,
        };
        cpu.reset(); // リセットベクタからスタートアドレスを読む
        cpu
    }

    /// RESET: $FFFC-$FFFD に書かれたアドレスへジャンプする。
    /// 電源投入時またはリセットボタン押下時に呼ばれる。
    pub fn reset(&mut self) {
        self.sp = 0xFD;
        self.p = FLAG_U | FLAG_I;
        self.pc = self.bus.read_u16(0xFFFC); // リセットベクタ
    }

    /// NMI（Non-Maskable Interrupt）: VBlank など PPU が発火する割り込み。
    /// PC とフラグをスタックに積み、$FFFA-$FFFB のベクタへジャンプする。
    pub fn nmi(&mut self) {
        self.push_u16(self.pc);
        let mut p = self.p;
        p &= !FLAG_B; // NMI では B フラグを立てない
        p |= FLAG_U;
        self.push_u8(p);
        self.set_flag(FLAG_I, true); // NMI 処理中は IRQ を禁止
        self.pc = self.bus.read_u16(0xFFFA); // NMI ベクタ
        self.tick(7);
    }

    /// 1 命令を実行する。
    /// OAM DMA による CPU スタール中はサイクルを消費するだけ。
    /// NMI が pending なら割り込みを処理する。
    pub fn step(&mut self) {
        // OAM DMA 転送中は CPU が止まる
        // 256 バイト × 2 サイクル（read 1 + write 1）= 512 サイクル
        // + 開始前の待機 1 サイクル = 合計 513 サイクル
        // （実機では偶数/奇数サイクル開始で 513 or 514 だが mini では 513 で固定）
        if self.bus.has_cpu_stall() {
            self.cycles += 1;
            self.bus.step_cpu_stall_cycle();
            return;
        }

        // VBlank タイミングで PPU が NMI を要求する
        if self.bus.poll_nmi() {
            self.nmi();
            return;
        }

        let op = self.fetch_u8(); // オペコード取得（PC をインクリメント）
        // オペコードに対応する命令を呼び出す。
        // 各行の形式: オペコード => 命令(アドレッシングモード)
        match op {
            // ── ロード命令 ─────────────────────────────────────
            0xA9 => self.lda(AddrMode::Imm),  // LDA: A にメモリ値をロード
            0xA5 => self.lda(AddrMode::Zp),
            0xB5 => self.lda(AddrMode::ZpX),
            0xAD => self.lda(AddrMode::Abs),
            0xBD => self.lda(AddrMode::AbsX),
            0xB9 => self.lda(AddrMode::AbsY),
            0xA1 => self.lda(AddrMode::IndX),
            0xB1 => self.lda(AddrMode::IndY),

            0xA2 => self.ldx(AddrMode::Imm),  // LDX: X にロード
            0xA6 => self.ldx(AddrMode::Zp),
            0xAE => self.ldx(AddrMode::Abs),
            0xB6 => self.ldx(AddrMode::ZpY),
            0xBE => self.ldx(AddrMode::AbsY),

            0xA0 => self.ldy(AddrMode::Imm),  // LDY: Y にロード
            0xA4 => self.ldy(AddrMode::Zp),
            0xB4 => self.ldy(AddrMode::ZpX),
            0xAC => self.ldy(AddrMode::Abs),
            0xBC => self.ldy(AddrMode::AbsX),

            // ── ストア命令 ─────────────────────────────────────
            0x85 => self.sta(AddrMode::Zp),   // STA: A をメモリに書き込む
            0x95 => self.sta(AddrMode::ZpX),
            0x8D => self.sta(AddrMode::Abs),
            0x9D => self.sta(AddrMode::AbsX),
            0x99 => self.sta(AddrMode::AbsY),
            0x81 => self.sta(AddrMode::IndX),
            0x91 => self.sta(AddrMode::IndY),

            0x86 => self.stx(AddrMode::Zp),   // STX: X をメモリに書き込む
            0x8E => self.stx(AddrMode::Abs),
            0x96 => self.stx(AddrMode::ZpY),

            0x84 => self.sty(AddrMode::Zp),   // STY: Y をメモリに書き込む
            0x94 => self.sty(AddrMode::ZpX),
            0x8C => self.sty(AddrMode::Abs),

            // ── レジスタ間転送 ─────────────────────────────────
            0xAA => self.tax(), // A → X
            0xA8 => self.tay(), // A → Y
            0x8A => self.txa(), // X → A
            0x98 => self.tya(), // Y → A
            0xBA => self.tsx(), // SP → X
            0x9A => self.txs(), // X → SP（フラグ変化なし）

            // ── スタック操作 ───────────────────────────────────
            0x48 => self.pha(), // A をスタックに push
            0x68 => self.pla(), // スタックから A に pop
            0x08 => self.php(), // P（フラグ）をスタックに push
            0x28 => self.plp(), // スタックから P に pop

            // ── 論理・算術演算 ─────────────────────────────────
            0x29 => self.and(AddrMode::Imm), // AND: A &= operand
            0x25 => self.and(AddrMode::Zp),
            0x2D => self.and(AddrMode::Abs),
            0x09 => self.ora(AddrMode::Imm), // ORA: A |= operand
            0x05 => self.ora(AddrMode::Zp),
            0x0D => self.ora(AddrMode::Abs),
            0x69 => self.adc(AddrMode::Imm), // ADC: A += operand + C
            0x65 => self.adc(AddrMode::Zp),

            0x24 => self.bit(AddrMode::Zp),  // BIT: フラグ検査（A は変化しない）
            0x2C => self.bit(AddrMode::Abs),

            0xC9 => self.cmp(AddrMode::Imm), // CMP: A - operand でフラグ設定
            0xC5 => self.cmp(AddrMode::Zp),
            0xCD => self.cmp(AddrMode::Abs),

            // ── インクリメント / デクリメント ─────────────────
            0xE6 => self.inc(AddrMode::Zp),  // INC: メモリを +1
            0xEE => self.inc(AddrMode::Abs),
            0xC6 => self.dec(AddrMode::Zp),  // DEC: メモリを -1
            0xCE => self.dec(AddrMode::Abs),

            0xE8 => self.inx(), // X++
            0xC8 => self.iny(), // Y++
            0xCA => self.dex(), // X--
            0x88 => self.dey(), // Y--

            // ── ジャンプ・サブルーチン ─────────────────────────
            0x4C => self.jmp_abs(), // JMP: 絶対アドレスへジャンプ
            0x20 => self.jsr(),     // JSR: サブルーチン呼び出し（戻り先をスタックに積む）
            0x60 => self.rts(),     // RTS: サブルーチンから復帰
            0x40 => self.rti(),     // RTI: 割り込みから復帰（P と PC を復元）
            0x00 => self.brk(),     // BRK: ソフト割り込み

            // ── 条件分岐 ───────────────────────────────────────
            // 各命令は 1 バイトの符号付きオフセットを持つ（-128〜+127）
            0x10 => self.branch(!self.get_flag(FLAG_N)), // BPL: N=0 なら分岐
            0x30 => self.branch(self.get_flag(FLAG_N)),  // BMI: N=1 なら分岐
            0x50 => self.branch(!self.get_flag(FLAG_V)), // BVC: V=0 なら分岐
            0x70 => self.branch(self.get_flag(FLAG_V)),  // BVS: V=1 なら分岐
            0x90 => self.branch(!self.get_flag(FLAG_C)), // BCC: C=0 なら分岐
            0xB0 => self.branch(self.get_flag(FLAG_C)),  // BCS: C=1 なら分岐
            0xD0 => self.branch(!self.get_flag(FLAG_Z)), // BNE: Z=0 なら分岐
            0xF0 => self.branch(self.get_flag(FLAG_Z)),  // BEQ: Z=1 なら分岐

            // ── フラグ操作 ─────────────────────────────────────
            0x18 => self.clc(), // C クリア
            0x38 => self.sec(), // C セット
            0x58 => self.cli(), // I クリア（IRQ 許可）
            0x78 => self.sei(), // I セット（IRQ 禁止）
            0xD8 => self.cld(), // D クリア（BCD モード無効化; NES では D は使わない）

            // ── シフト・ローテート ─────────────────────────────
            0x26 => self.rol_zp(), // ROL: C を巻き込んだ左ローテート（ゼロページ）
            0x0A => self.asl_a(),  // ASL: A を左シフト（最上位ビットが C へ）
            0x4A => self.lsr_a(),  // LSR: A を右シフト（最下位ビットが C へ）
            0xEA => self.nop(),    // NOP: 何もしない（2 サイクル消費）

            _ => self.nop(), // 未実装命令は NOP 扱い
        }
    }

    /// n サイクル分 PPU/APU を進める。CPU サイクルと同期するために必ず呼ぶ。
    fn tick(&mut self, n: usize) {
        self.cycles += n as u64;
        self.bus.step_timing(n); // CPU 1 サイクル = PPU 3 サイクル
    }

    /// PC から 1 バイト読み取り、PC を +1 する。
    fn fetch_u8(&mut self) -> u8 {
        let b = self.bus.read_u8(self.pc);
        self.pc = self.pc.wrapping_add(1);
        b
    }

    /// PC から 2 バイト読み取る（リトルエンディアン: 下位バイトが先）。
    fn fetch_u16(&mut self) -> u16 {
        let lo = self.fetch_u8() as u16;
        let hi = self.fetch_u8() as u16;
        (hi << 8) | lo
    }

    /// Zero フラグと Negative フラグを value に応じて更新する。
    /// ほぼすべての演算命令で使う共通処理。
    fn set_zn(&mut self, value: u8) {
        self.set_flag(FLAG_Z, value == 0);
        self.set_flag(FLAG_N, value & 0x80 != 0); // bit7 が 1 なら負数
    }

    fn set_flag(&mut self, flag: u8, enabled: bool) {
        if enabled {
            self.p |= flag;
        } else {
            self.p &= !flag;
        }
    }

    fn get_flag(&self, flag: u8) -> bool {
        self.p & flag != 0
    }

    /// スタックに 1 バイト push する。
    /// スタックは $0100〜$01FF で、SP は書き込み後に 1 減る（下方向に伸びる）。
    fn push_u8(&mut self, value: u8) {
        let addr = 0x0100 | self.sp as u16;
        self.bus.write_u8(addr, value);
        self.sp = self.sp.wrapping_sub(1);
    }

    /// スタックから 1 バイト pop する（SP を先に +1 してから読む）。
    fn pop_u8(&mut self) -> u8 {
        self.sp = self.sp.wrapping_add(1);
        let addr = 0x0100 | self.sp as u16;
        self.bus.read_u8(addr)
    }

    /// 2 バイト値を push する（上位バイト先に push → リトルエンディアン逆順）。
    fn push_u16(&mut self, value: u16) {
        self.push_u8((value >> 8) as u8); // 上位バイトを先に
        self.push_u8(value as u8);        // 下位バイトを後に
    }

    /// 2 バイト値を pop する（下位バイト先に pop）。
    fn pop_u16(&mut self) -> u16 {
        let lo = self.pop_u8() as u16;
        let hi = self.pop_u8() as u16;
        (hi << 8) | lo
    }

    /// アドレッシングモードに従って実効アドレスを計算する。
    /// `_page_cross`: ページをまたいだ場合に追加サイクルが必要な命令で true にする（mini では省略）。
    fn addr(&mut self, mode: AddrMode, _page_cross: bool) -> u16 {
        match mode {
            AddrMode::Zp  => self.fetch_u8() as u16,
            AddrMode::ZpX => self.fetch_u8().wrapping_add(self.x) as u16,
            AddrMode::ZpY => self.fetch_u8().wrapping_add(self.y) as u16,
            AddrMode::Abs => self.fetch_u16(),
            AddrMode::AbsX => self.fetch_u16().wrapping_add(self.x as u16),
            AddrMode::AbsY => self.fetch_u16().wrapping_add(self.y as u16),
            AddrMode::IndX => {
                // (zp,X): ゼロページ + X のアドレスを間接参照
                let zp = self.fetch_u8().wrapping_add(self.x);
                let lo = self.bus.read_u8(zp as u16) as u16;
                let hi = self.bus.read_u8(zp.wrapping_add(1) as u16) as u16;
                (hi << 8) | lo
            }
            AddrMode::IndY => {
                // (zp),Y: ゼロページを間接参照してから Y を加算
                let zp = self.fetch_u8();
                let lo = self.bus.read_u8(zp as u16) as u16;
                let hi = self.bus.read_u8(zp.wrapping_add(1) as u16) as u16;
                ((hi << 8) | lo).wrapping_add(self.y as u16)
            }
            _ => 0,
        }
    }

    /// モードに応じてオペランドの値を読む。Imm はフェッチ、それ以外はアドレス経由。
    fn read_mode(&mut self, mode: AddrMode) -> u8 {
        match mode {
            AddrMode::Imm => self.fetch_u8(),
            _ => {
                let addr = self.addr(mode, true);
                self.bus.read_u8(addr)
            }
        }
    }

    fn write_mode(&mut self, mode: AddrMode, value: u8) {
        let addr = self.addr(mode, false);
        self.bus.write_u8(addr, value);
    }

    fn lda(&mut self, mode: AddrMode) {
        self.a = self.read_mode(mode);
        self.set_zn(self.a);
        self.tick(match mode {
            AddrMode::Imm => 2,
            AddrMode::Zp => 3,
            AddrMode::ZpX => 4,
            AddrMode::Abs => 4,
            AddrMode::AbsX | AddrMode::AbsY => 4,
            AddrMode::IndX => 6,
            AddrMode::IndY => 5,
            _ => 2,
        });
    }

    fn ldx(&mut self, mode: AddrMode) {
        self.x = self.read_mode(mode);
        self.set_zn(self.x);
        self.tick(match mode {
            AddrMode::Imm => 2,
            AddrMode::Zp => 3,
            AddrMode::ZpY | AddrMode::AbsY => 4,
            AddrMode::Abs => 4,
            _ => 2,
        });
    }

    fn ldy(&mut self, mode: AddrMode) {
        self.y = self.read_mode(mode);
        self.set_zn(self.y);
        self.tick(match mode {
            AddrMode::Imm => 2,
            AddrMode::Zp => 3,
            AddrMode::ZpX | AddrMode::AbsX => 4,
            AddrMode::Abs => 4,
            _ => 2,
        });
    }

    fn sta(&mut self, mode: AddrMode) {
        self.write_mode(mode, self.a);
        self.tick(match mode {
            AddrMode::Zp => 3,
            AddrMode::ZpX => 4,
            AddrMode::Abs => 4,
            AddrMode::AbsX | AddrMode::AbsY => 5,
            AddrMode::IndX | AddrMode::IndY => 6,
            _ => 3,
        });
    }

    fn stx(&mut self, mode: AddrMode) {
        self.write_mode(mode, self.x);
        self.tick(match mode {
            AddrMode::Zp => 3,
            AddrMode::ZpY => 4,
            AddrMode::Abs => 4,
            _ => 3,
        });
    }

    fn sty(&mut self, mode: AddrMode) {
        self.write_mode(mode, self.y);
        self.tick(match mode {
            AddrMode::Zp => 3,
            AddrMode::ZpX => 4,
            AddrMode::Abs => 4,
            _ => 3,
        });
    }

    fn tax(&mut self) {
        self.x = self.a;
        self.set_zn(self.x);
        self.tick(2);
    }
    fn tay(&mut self) {
        self.y = self.a;
        self.set_zn(self.y);
        self.tick(2);
    }
    fn txa(&mut self) {
        self.a = self.x;
        self.set_zn(self.a);
        self.tick(2);
    }
    fn tya(&mut self) {
        self.a = self.y;
        self.set_zn(self.a);
        self.tick(2);
    }
    fn tsx(&mut self) {
        self.x = self.sp;
        self.set_zn(self.x);
        self.tick(2);
    }
    fn txs(&mut self) {
        self.sp = self.x;
        self.tick(2);
    }

    fn pha(&mut self) {
        self.push_u8(self.a);
        self.tick(3);
    }
    fn pla(&mut self) {
        self.a = self.pop_u8();
        self.set_zn(self.a);
        self.tick(4);
    }
    fn php(&mut self) {
        self.push_u8(self.p | FLAG_B | FLAG_U);
        self.tick(3);
    }
    fn plp(&mut self) {
        self.p = (self.pop_u8() | FLAG_U) & !FLAG_B;
        self.tick(4);
    }

    fn and(&mut self, mode: AddrMode) {
        self.a &= self.read_mode(mode);
        self.set_zn(self.a);
        self.tick(match mode {
            AddrMode::Imm => 2,
            AddrMode::Zp => 3,
            AddrMode::Abs => 4,
            _ => 2,
        });
    }
    fn ora(&mut self, mode: AddrMode) {
        self.a |= self.read_mode(mode);
        self.set_zn(self.a);
        self.tick(match mode {
            AddrMode::Imm => 2,
            AddrMode::Zp => 3,
            AddrMode::Abs => 4,
            _ => 2,
        });
    }
    fn adc(&mut self, mode: AddrMode) {
        let value = self.read_mode(mode);
        let carry_in = if self.get_flag(FLAG_C) { 1u16 } else { 0u16 };
        let a = self.a as u16;
        let b = value as u16;
        let sum = a + b + carry_in;
        let result = sum as u8;
        self.set_flag(FLAG_C, sum > 0xFF); // 8 ビットを超えたら桁あふれ
        // オーバーフロー: 同符号の数を足したのに異符号になった場合（符号付き演算の溢れ）
        self.set_flag(FLAG_V, (!(self.a ^ value) & (self.a ^ result) & 0x80) != 0);
        self.a = result;
        self.set_zn(self.a);
        self.tick(match mode {
            AddrMode::Imm => 2,
            AddrMode::Zp => 3,
            _ => 2,
        });
    }

    fn bit(&mut self, mode: AddrMode) {
        let value = self.read_mode(mode);
        self.set_flag(FLAG_Z, self.a & value == 0);
        self.set_flag(FLAG_V, value & 0x40 != 0);
        self.set_flag(FLAG_N, value & 0x80 != 0);
        self.tick(match mode {
            AddrMode::Zp => 3,
            AddrMode::Abs => 4,
            _ => 3,
        });
    }

    fn cmp(&mut self, mode: AddrMode) {
        let value = self.read_mode(mode);
        let result = self.a.wrapping_sub(value);
        self.set_flag(FLAG_C, self.a >= value);
        self.set_zn(result);
        self.tick(match mode {
            AddrMode::Imm => 2,
            AddrMode::Zp => 3,
            AddrMode::Abs => 4,
            _ => 2,
        });
    }

    fn inc(&mut self, mode: AddrMode) {
        let addr = self.addr(mode, false);
        let v = self.bus.read_u8(addr).wrapping_add(1);
        self.bus.write_u8(addr, v);
        self.tick(match mode {
            AddrMode::Zp => 5,
            AddrMode::Abs => 6,
            _ => 5,
        });
    }
    fn dec(&mut self, mode: AddrMode) {
        let addr = self.addr(mode, false);
        let v = self.bus.read_u8(addr).wrapping_sub(1);
        self.bus.write_u8(addr, v);
        self.tick(match mode {
            AddrMode::Zp => 5,
            AddrMode::Abs => 6,
            _ => 5,
        });
    }

    fn inx(&mut self) {
        self.x = self.x.wrapping_add(1);
        self.set_zn(self.x);
        self.tick(2);
    }
    fn iny(&mut self) {
        self.y = self.y.wrapping_add(1);
        self.set_zn(self.y);
        self.tick(2);
    }
    fn dex(&mut self) {
        self.x = self.x.wrapping_sub(1);
        self.set_zn(self.x);
        self.tick(2);
    }
    fn dey(&mut self) {
        self.y = self.y.wrapping_sub(1);
        self.set_zn(self.y);
        self.tick(2);
    }

    fn jmp_abs(&mut self) {
        self.pc = self.fetch_u16();
        self.tick(3);
    }

    /// JSR: サブルーチン呼び出し。戻り先 (PC-1) をスタックに push してジャンプ。
    /// RTS では pop した値に +1 して PC に戻す（オフセット補正のため -1 を積む）。
    fn jsr(&mut self) {
        let addr = self.fetch_u16();
        self.push_u16(self.pc - 1); // RTS で +1 されるので、実際の戻り先 -1 を積む
        self.pc = addr;
        self.tick(6);
    }

    fn rts(&mut self) {
        self.pc = self.pop_u16() + 1; // JSR が -1 して積んだので +1 して補正
        self.tick(6);
    }

    /// RTI: 割り込みハンドラから復帰。P と PC を順にスタックから復元する。
    fn rti(&mut self) {
        self.p = (self.pop_u8() | FLAG_U) & !FLAG_B; // B フラグはソフトウェアからは見えない
        self.pc = self.pop_u16();
        self.tick(6);
    }

    /// BRK: ソフト割り込み。IRQ ベクタ ($FFFE-$FFFF) へジャンプ。
    /// B フラグを立ててスタックに積むことで NMI/IRQ と区別できる。
    fn brk(&mut self) {
        self.pc = self.pc.wrapping_add(1); // BRK はパッドバイトを 1 バイト持つ
        self.push_u16(self.pc);
        self.push_u8(self.p | FLAG_B | FLAG_U); // B フラグを立てて push
        self.set_flag(FLAG_I, true);
        self.pc = self.bus.read_u16(0xFFFE); // IRQ/BRK ベクタ
        self.tick(7);
    }

    /// 条件分岐命令の共通処理。
    /// 分岐しない: 2 サイクル / 分岐する: +1 サイクル / ページまたぎ: さらに +1 サイクル。
    fn branch(&mut self, take: bool) {
        let offset = self.fetch_u8() as i8; // 符号付き 8 ビットオフセット
        self.tick(2);
        if take {
            self.tick(1); // 分岐成立で 1 サイクル追加
            let new_pc = self.pc as i32 + offset as i32;
            if (self.pc & 0xFF00) != ((new_pc as u16) & 0xFF00) {
                self.tick(1); // ページまたぎでさらに 1 サイクル追加
            }
            self.pc = new_pc as u16;
        }
    }

    fn clc(&mut self) {
        self.set_flag(FLAG_C, false);
        self.tick(2);
    }
    fn sec(&mut self) {
        self.set_flag(FLAG_C, true);
        self.tick(2);
    }
    fn cli(&mut self) {
        self.set_flag(FLAG_I, false);
        self.tick(2);
    }
    fn sei(&mut self) {
        self.set_flag(FLAG_I, true);
        self.tick(2);
    }
    fn cld(&mut self) {
        // D（BCD モード）フラグをクリア。NES の 6502 は BCD をサポートしないが
        // 一部のゲームが起動時に CLD を実行するため実装が必要。
        self.tick(2);
    }

    fn nop(&mut self) {
        self.tick(2);
    }

    fn asl_a(&mut self) {
        let value = self.a;
        self.set_flag(FLAG_C, value & 0x80 != 0);
        self.a = value << 1;
        self.set_zn(self.a);
        self.tick(2);
    }

    fn lsr_a(&mut self) {
        let value = self.a;
        self.set_flag(FLAG_C, value & 0x01 != 0);
        self.a = value >> 1;
        self.set_zn(self.a);
        self.tick(2);
    }

    fn rol_zp(&mut self) {
        let addr = self.fetch_u8() as u16;
        let value = self.bus.read_u8(addr);
        let carry = self.get_flag(FLAG_C) as u8;
        let result = (value << 1) | carry;
        self.bus.write_u8(addr, result);
        self.set_flag(FLAG_C, value & 0x80 != 0);
        self.set_zn(result);
        self.tick(5);
    }
}
