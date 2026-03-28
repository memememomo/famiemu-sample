//! ステップ04: バスとメモリマップ（NROM のみ）
//!
//! NES の CPU アドレス空間（$0000〜$FFFF）へのアクセスをまとめて管理する。
//! 主なマッピング:
//!   $0000〜$07FF  2KB 内部 RAM（$0800〜$1FFF はミラー）
//!   $2000〜$3FFF  PPU レジスタ（8 バイトを繰り返しミラー）
//!   $4000〜$4015  APU レジスタ
//!   $4016         コントローラー 1 読み書き
//!   $4014         OAM DMA（書き込み専用）
//!   $8000〜$FFFF  PRG ROM（16KB は $C000〜$FFFF にミラー）

use crate::apu::Apu;
use crate::ines::Rom;
use crate::ppu::Ppu;

pub struct Bus {
    ram: [u8; 2048],    // 内部 RAM（実際は 2KB、$1FFF まで繰り返しミラー）
    prg_rom: Vec<u8>,   // カートリッジの PRG ROM（16KB または 32KB）
    prg_16k: bool,      // true なら $8000 と $C000 の両方に同じ 16KB を配置
    pub ppu: Ppu,
    joy1_state: u8,     // コントローラー 1 の現在のボタン状態（ゲームループで更新）
    joy1_shift: u8,     // ストローブ解除後に 1 ビットずつシフトして読み出す
    joy_strobe: bool,   // true の間は joy1_state を joy1_shift に即時反映し続ける
    pub cpu_stall_cycles: u16, // OAM DMA 中に CPU を止めるカウンタ
    apu: Apu,
}

impl Bus {
    pub fn new(rom: Rom) -> Self {
        let prg_16k = rom.prg_rom.len() == 16 * 1024;
        let ppu = Ppu::new(rom.chr_rom, rom.chr_is_ram, rom.mirroring);
        Self {
            ram: [0; 2048],
            prg_rom: rom.prg_rom,
            prg_16k,
            ppu,
            joy1_state: 0,
            joy1_shift: 0,
            joy_strobe: false,
            cpu_stall_cycles: 0,
            apu: Apu::new(),
        }
    }

    pub fn has_cpu_stall(&self) -> bool {
        self.cpu_stall_cycles > 0
    }

    pub fn step_cpu_stall_cycle(&mut self) {
        if self.cpu_stall_cycles > 0 {
            self.cpu_stall_cycles -= 1;
            self.step_timing(1);
        }
    }

    pub fn set_joy1_state(&mut self, state: u8) {
        self.joy1_state = state;
        if self.joy_strobe {
            self.joy1_shift = state;
        }
    }

    pub fn read_u8(&mut self, addr: u16) -> u8 {
        match addr {
            // $0000〜$1FFF: 2KB RAM（$0800〜$1FFF は $0000〜$07FF のミラー）
            0x0000..=0x1FFF => self.ram[(addr as usize) & 0x07FF],
            // $2000〜$3FFF: PPU レジスタ（8 本を $3FFF まで繰り返しミラー）
            0x2000..=0x3FFF => self.ppu.cpu_read(0x2000 + (addr & 7)),
            // $4015: APU ステータス読み取り
            0x4015 => self.apu.read_status(),
            // $4016: コントローラー 1 ─ 1 回読むごとにボタン状態を 1 ビットずつ返す
            0x4016 => {
                let v = self.joy1_shift & 1;
                if !self.joy_strobe {
                    self.joy1_shift >>= 1; // ストローブ解除中: 次のビットへシフト
                }
                v | 0x40 // bit6 は常に 1（オープンバスの値）
            }
            // $8000〜$FFFF: PRG ROM（16KB の場合は $C000〜$FFFF にもミラー）
            0x8000..=0xFFFF => {
                let i = (addr as usize) - 0x8000;
                let i = if self.prg_16k { i & 0x3FFF } else { i };
                self.prg_rom.get(i).copied().unwrap_or(0)
            }
            _ => 0,
        }
    }

    pub fn write_u8(&mut self, addr: u16, value: u8) {
        match addr {
            // $0000〜$1FFF: RAM 書き込み（ミラー対応）
            0x0000..=0x1FFF => self.ram[(addr as usize) & 0x07FF] = value,
            // $2000〜$3FFF: PPU レジスタ書き込み
            0x2000..=0x3FFF => self.ppu.cpu_write(0x2000 + (addr & 7), value),
            // $4000〜$4013, $4015: APU パルス・三角波・ノイズ・DMCチャンネルのレジスタ
            0x4000..=0x4013 | 0x4015 => self.apu.write(addr, value),
            // $4016: コントローラーストローブ ─ bit0=1 で状態ラッチ、0 でシリアル読み出し開始
            0x4016 => {
                self.joy_strobe = value & 1 != 0;
                if self.joy_strobe {
                    self.joy1_shift = self.joy1_state; // ボタン状態をシフトレジスタへコピー
                }
            }
            // $4014: OAM DMA ─ value << 8 のページ 256 バイトをまるごと OAM に転送する
            // CPUは 513 サイクル停止する（偶数サイクル時は 513、奇数なら 514 が正確だが簡略化）
            0x4014 => {
                let base = (value as u16) << 8;
                let mut page = [0u8; 256];
                for (i, b) in page.iter_mut().enumerate() {
                    *b = self.read_u8(base + i as u16);
                }
                self.ppu.oam_dma_write(&page);
                self.cpu_stall_cycles = self.cpu_stall_cycles.saturating_add(513);
            }
            _ => {}
        }
    }

    pub fn read_u16(&mut self, addr: u16) -> u16 {
        let lo = self.read_u8(addr) as u16;
        let hi = self.read_u8(addr + 1) as u16;
        lo | (hi << 8)
    }

    /// CPU n サイクル分だけ PPU と APU を進める。
    /// NES のクロック比率: CPU 1 サイクル = PPU 3 サイクル = APU 1 サイクル。
    pub fn step_timing(&mut self, cpu_cycles: usize) {
        for _ in 0..cpu_cycles {
            self.apu.step();       // APU: CPU と 1:1
            for _ in 0..3 {
                self.ppu.step();   // PPU: CPU の 3 倍速
            }
        }
    }

    pub fn poll_nmi(&mut self) -> bool {
        self.ppu.take_nmi()
    }

    pub fn frame_ready(&self) -> bool {
        self.ppu.frame_ready
    }

    pub fn clear_frame_ready(&mut self) {
        self.ppu.frame_ready = false;
    }

    pub fn take_audio_samples(&mut self) -> Vec<f32> {
        self.apu.take_samples()
    }

    /// NTSC PPU は 341×262 ドット/フレーム。CPU 1 サイクルごとに PPU を 3 進める簡略モデルでは
    /// 1 フレームで PPU は 3×(CPU サイクル) ドットしか進まず、89342 と一致しない（余り 2）。
    /// その結果 VBlank の位相がフレームごとにずれ、描画や NMI のタイミングが不安定になることがある。
    /// フレーム境界（`frame_ready` 直後）に PPU を 2 ドットだけ追い込み、位相を補正する。
    pub fn end_frame_ntsc_align(&mut self) {
        self.ppu.step();
        self.ppu.step();
        // APU は CPU と 1:1。2 PPU ドット ≒ 2/3 CPU サイクル分の近似として 1 回だけ進める。
        self.apu.step();
    }
}
