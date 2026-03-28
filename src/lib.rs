//! ステップ01 & 07: Web 公開用エントリ

mod apu;
mod bus;
mod cpu;
mod emulator;
mod ines;
mod ppu;

use emulator::Emulator;
use wasm_bindgen::prelude::*;

#[wasm_bindgen(start)]
pub fn init_panic_hook() {
    console_error_panic_hook::set_once();
}

/// ブラウザから呼ぶ最小エミュレーター。ROM を渡して 1 フレーム進め、フレームバッファを返す。
#[wasm_bindgen]
pub struct WasmEmulator {
    emu: Emulator,
    frame_buffer: Vec<u8>,
}

#[wasm_bindgen]
impl WasmEmulator {
    #[wasm_bindgen(constructor)]
    pub fn new(rom: &[u8]) -> Result<WasmEmulator, JsValue> {
        let emu = Emulator::from_rom_bytes(rom).map_err(|e| JsValue::from_str(&e))?;
        let frame_buffer = vec![0u8; 256 * 240 * 4];
        Ok(WasmEmulator { emu, frame_buffer })
    }

    /// コントローラー 1 の状態を設定する。bit0=A, bit1=B, bit2=Select, bit3=Start, bit4=Up, bit5=Down, bit6=Left, bit7=Right
    #[wasm_bindgen]
    pub fn set_joy_state(&mut self, state: u8) {
        self.emu.set_joy1_state(state);
    }

    /// 1 フレーム実行する。
    #[wasm_bindgen]
    pub fn step_frame(&mut self) {
        self.emu.step_frame_into(&mut self.frame_buffer);
    }

    /// フレームバッファの先頭ポインタ（ImageData 用）。
    #[wasm_bindgen]
    pub fn frame_buffer_ptr(&self) -> *const u8 {
        self.frame_buffer.as_ptr()
    }

    /// フレームバッファの長さ（256*240*4）。
    #[wasm_bindgen]
    pub fn frame_buffer_len(&self) -> usize {
        self.frame_buffer.len()
    }

    /// 生成済みの音声サンプルを取り出す（mono f32）。
    #[wasm_bindgen]
    pub fn take_audio_samples(&mut self) -> Vec<f32> {
        self.emu.take_audio_samples()
    }
}
