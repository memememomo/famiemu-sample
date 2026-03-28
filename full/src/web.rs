use wasm_bindgen::prelude::*;

use crate::emulator::{Emulator, RunResult};

#[wasm_bindgen]
pub struct WasmCpuState {
    pc: u16,
    a: u8,
    x: u8,
    y: u8,
    sp: u8,
    p: u8,
    cycles: f64,
}

#[wasm_bindgen]
impl WasmCpuState {
    #[wasm_bindgen(getter)]
    pub fn pc(&self) -> u16 {
        self.pc
    }

    #[wasm_bindgen(getter)]
    pub fn a(&self) -> u8 {
        self.a
    }

    #[wasm_bindgen(getter)]
    pub fn x(&self) -> u8 {
        self.x
    }

    #[wasm_bindgen(getter)]
    pub fn y(&self) -> u8 {
        self.y
    }

    #[wasm_bindgen(getter)]
    pub fn sp(&self) -> u8 {
        self.sp
    }

    #[wasm_bindgen(getter)]
    pub fn p(&self) -> u8 {
        self.p
    }

    #[wasm_bindgen(getter)]
    pub fn cycles(&self) -> f64 {
        self.cycles
    }
}

#[wasm_bindgen]
pub struct WasmEmulator {
    inner: Option<Emulator>,
}

#[wasm_bindgen]
impl WasmEmulator {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Self {
        console_error_panic_hook::set_once();
        Self { inner: None }
    }

    pub fn load_rom(&mut self, rom: &[u8]) -> Result<(), JsValue> {
        let emu = Emulator::from_rom_bytes(rom).map_err(|e| JsValue::from_str(&e))?;
        self.inner = Some(emu);
        Ok(())
    }

    pub fn step_frame(&mut self) -> Result<(), JsValue> {
        let emu = self
            .inner
            .as_mut()
            .ok_or_else(|| JsValue::from_str("ROM not loaded"))?;
        emu.step_frame();
        Ok(())
    }

    pub fn step_instruction(&mut self) -> Result<(), JsValue> {
        let emu = self
            .inner
            .as_mut()
            .ok_or_else(|| JsValue::from_str("ROM not loaded"))?;
        emu.step_instruction();
        Ok(())
    }

    pub fn frame_rgba(&self) -> Result<Vec<u8>, JsValue> {
        let emu = self
            .inner
            .as_ref()
            .ok_or_else(|| JsValue::from_str("ROM not loaded"))?;
        Ok(emu.framebuffer().to_vec())
    }

    pub fn set_joy1_state(&mut self, state: u8) -> Result<(), JsValue> {
        let emu = self
            .inner
            .as_mut()
            .ok_or_else(|| JsValue::from_str("ROM not loaded"))?;
        emu.set_joy1_state(state);
        Ok(())
    }

    pub fn take_audio_samples(&mut self) -> Result<Vec<f32>, JsValue> {
        let emu = self
            .inner
            .as_mut()
            .ok_or_else(|| JsValue::from_str("ROM not loaded"))?;
        Ok(emu.take_audio_samples())
    }

    pub fn cpu_state(&self) -> Result<WasmCpuState, JsValue> {
        let emu = self
            .inner
            .as_ref()
            .ok_or_else(|| JsValue::from_str("ROM not loaded"))?;
        let state = emu.cpu_state();
        Ok(WasmCpuState {
            pc: state.pc,
            a: state.a,
            x: state.x,
            y: state.y,
            sp: state.sp,
            p: state.p,
            cycles: state.cycles as f64,
        })
    }

    pub fn read_cpu_mem_range(&self, start: u16, len: u16) -> Result<Vec<u8>, JsValue> {
        let emu = self
            .inner
            .as_ref()
            .ok_or_else(|| JsValue::from_str("ROM not loaded"))?;
        Ok(emu.read_cpu_mem_range(start, len as usize))
    }

    pub fn add_breakpoint(&mut self, addr: u16) -> Result<(), JsValue> {
        let emu = self
            .inner
            .as_mut()
            .ok_or_else(|| JsValue::from_str("ROM not loaded"))?;
        emu.add_breakpoint(addr);
        Ok(())
    }

    pub fn remove_breakpoint(&mut self, addr: u16) -> Result<(), JsValue> {
        let emu = self
            .inner
            .as_mut()
            .ok_or_else(|| JsValue::from_str("ROM not loaded"))?;
        emu.remove_breakpoint(addr);
        Ok(())
    }

    pub fn clear_breakpoints(&mut self) -> Result<(), JsValue> {
        let emu = self
            .inner
            .as_mut()
            .ok_or_else(|| JsValue::from_str("ROM not loaded"))?;
        emu.clear_breakpoints();
        Ok(())
    }

    pub fn breakpoints(&self) -> Result<Vec<u16>, JsValue> {
        let emu = self
            .inner
            .as_ref()
            .ok_or_else(|| JsValue::from_str("ROM not loaded"))?;
        Ok(emu.breakpoints())
    }

    pub fn run_until_breakpoint(&mut self, max_instructions: u32) -> Result<i32, JsValue> {
        let emu = self
            .inner
            .as_mut()
            .ok_or_else(|| JsValue::from_str("ROM not loaded"))?;
        match emu.run_until_breakpoint(max_instructions as u64) {
            RunResult::Breakpoint(addr) => Ok(addr as i32),
            RunResult::MaxInstructions => Ok(-1),
        }
    }

    pub fn set_trace_enabled(&mut self, enabled: bool) -> Result<(), JsValue> {
        let emu = self
            .inner
            .as_mut()
            .ok_or_else(|| JsValue::from_str("ROM not loaded"))?;
        emu.set_trace_enabled(enabled);
        Ok(())
    }

    pub fn trace_enabled(&self) -> Result<bool, JsValue> {
        let emu = self
            .inner
            .as_ref()
            .ok_or_else(|| JsValue::from_str("ROM not loaded"))?;
        Ok(emu.trace_enabled())
    }

    pub fn set_trace_capacity(&mut self, capacity: u16) -> Result<(), JsValue> {
        let emu = self
            .inner
            .as_mut()
            .ok_or_else(|| JsValue::from_str("ROM not loaded"))?;
        emu.set_trace_capacity(capacity as usize);
        Ok(())
    }

    pub fn clear_trace(&mut self) -> Result<(), JsValue> {
        let emu = self
            .inner
            .as_mut()
            .ok_or_else(|| JsValue::from_str("ROM not loaded"))?;
        emu.clear_trace();
        Ok(())
    }

    pub fn trace_lines(&self, max_lines: u16) -> Result<Vec<JsValue>, JsValue> {
        let emu = self
            .inner
            .as_ref()
            .ok_or_else(|| JsValue::from_str("ROM not loaded"))?;
        let out = emu
            .trace_lines(max_lines as usize)
            .into_iter()
            .map(|s| JsValue::from_str(&s))
            .collect::<Vec<JsValue>>();
        Ok(out)
    }
}
