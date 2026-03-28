//! ステップ06: エミュレーターループ
//!
//! ROM・Bus・CPU を組み合わせ、1 フレーム分を実行する高レベル API を提供する。
//! WASM 側 (lib.rs) やネイティブアプリはこのモジュールを通してエミュレーターを操作する。

use crate::bus::Bus;
use crate::cpu::Cpu;
use crate::ines::Rom;

pub struct Emulator {
    cpu: Cpu, // CPU がバスを内包し、バスが PPU/APU を内包する（所有権の連鎖）
}

impl Emulator {
    /// ROM バイト列からエミュレーターを初期化する。
    /// ROM のパースに失敗した場合はエラーメッセージを返す。
    pub fn from_rom_bytes(bytes: &[u8]) -> Result<Self, String> {
        let rom = Rom::parse(bytes)?;
        let bus = Bus::new(rom);
        let cpu = Cpu::new(bus); // CPU::new 内で reset() が呼ばれリセットベクタを読む
        Ok(Self { cpu })
    }

    /// コントローラー 1 のボタン状態を更新する。
    /// bit0=A, bit1=B, bit2=Select, bit3=Start, bit4=上, bit5=下, bit6=左, bit7=右
    pub fn set_joy1_state(&mut self, state: u8) {
        self.cpu.bus.set_joy1_state(state);
    }

    /// PPU が「フレーム完成」を通知するまで CPU ステップを繰り返す。
    /// 1 フレーム ≈ 29,780 CPU サイクル（NTSC: 341×262÷3）。
    pub fn step_frame(&mut self) {
        loop {
            self.cpu.step();
            if self.cpu.bus.frame_ready() {
                self.cpu.bus.clear_frame_ready();
                self.cpu.bus.end_frame_ntsc_align();
                break;
            }
        }
    }

    /// 1 フレーム実行し、フレームバッファを `out` にコピーする。
    /// `out` のサイズは 256×240×4 バイト（RGBA）であること。
    pub fn step_frame_into(&mut self, out: &mut [u8]) {
        self.step_frame();
        let src = self.cpu.bus.ppu.framebuffer();
        let len = out.len().min(src.len());
        out[..len].copy_from_slice(&src[..len]);
    }

    pub fn frame_buffer(&self) -> &[u8] {
        self.cpu.bus.ppu.framebuffer()
    }

    /// 蓄積された音声サンプル（mono f32、44.1 kHz）を取り出す。
    /// 取り出した後は空になる（drain 方式）。
    pub fn take_audio_samples(&mut self) -> Vec<f32> {
        self.cpu.bus.take_audio_samples()
    }
}
