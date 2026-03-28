use crate::bus::Bus;
use crate::cpu::Cpu;
use crate::ines::Rom;
use std::collections::{HashSet, VecDeque};

#[derive(Clone, Copy, Debug)]
pub struct CpuState {
    pub a: u8,
    pub x: u8,
    pub y: u8,
    pub sp: u8,
    pub pc: u16,
    pub p: u8,
    pub cycles: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunResult {
    Breakpoint(u16),
    MaxInstructions,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TraceAddrMode {
    Imp,
    Acc,
    Imm,
    Zp,
    ZpX,
    ZpY,
    Abs,
    AbsX,
    AbsY,
    Ind,
    IndX,
    IndY,
    Rel,
}

pub struct Emulator {
    cpu: Cpu,
    breakpoints: HashSet<u16>,
    trace_enabled: bool,
    trace_capacity: usize,
    trace: VecDeque<String>,
}

impl Emulator {
    pub fn from_rom_bytes(rom_bytes: &[u8]) -> Result<Self, String> {
        let rom = Rom::parse(rom_bytes)?;
        let bus = Bus::new(rom);
        let cpu = Cpu::new(bus);
        Ok(Self {
            cpu,
            breakpoints: HashSet::new(),
            trace_enabled: false,
            trace_capacity: 256,
            trace: VecDeque::new(),
        })
    }

    pub fn step_frame(&mut self) {
        loop {
            self.cpu.step();
            if self.cpu.bus.ppu.frame_ready {
                self.cpu.bus.ppu.frame_ready = false;
                break;
            }
        }
    }

    pub fn step_instruction(&mut self) {
        self.push_trace_line();
        self.cpu.step();
    }

    pub fn cpu_state(&self) -> CpuState {
        CpuState {
            a: self.cpu.a,
            x: self.cpu.x,
            y: self.cpu.y,
            sp: self.cpu.sp,
            pc: self.cpu.pc,
            p: self.cpu.p,
            cycles: self.cpu.cycles,
        }
    }

    pub fn read_cpu_mem_range(&self, start: u16, len: usize) -> Vec<u8> {
        let mut out = Vec::with_capacity(len);
        for i in 0..len {
            let addr = start.wrapping_add(i as u16);
            out.push(self.read_cpu_mem(addr));
        }
        out
    }

    pub fn add_breakpoint(&mut self, addr: u16) {
        self.breakpoints.insert(addr);
    }

    pub fn remove_breakpoint(&mut self, addr: u16) {
        self.breakpoints.remove(&addr);
    }

    pub fn clear_breakpoints(&mut self) {
        self.breakpoints.clear();
    }

    pub fn breakpoints(&self) -> Vec<u16> {
        let mut list: Vec<u16> = self.breakpoints.iter().copied().collect();
        list.sort_unstable();
        list
    }

    pub fn run_until_breakpoint(&mut self, max_instructions: u64) -> RunResult {
        for _ in 0..max_instructions {
            if self.breakpoints.contains(&self.cpu.pc) {
                return RunResult::Breakpoint(self.cpu.pc);
            }
            self.step_instruction();
        }
        RunResult::MaxInstructions
    }

    pub fn set_trace_enabled(&mut self, enabled: bool) {
        self.trace_enabled = enabled;
    }

    pub fn trace_enabled(&self) -> bool {
        self.trace_enabled
    }

    pub fn set_trace_capacity(&mut self, capacity: usize) {
        self.trace_capacity = capacity.max(1);
        while self.trace.len() > self.trace_capacity {
            self.trace.pop_front();
        }
    }

    pub fn clear_trace(&mut self) {
        self.trace.clear();
    }

    pub fn trace_lines(&self, max_lines: usize) -> Vec<String> {
        if max_lines == 0 {
            return Vec::new();
        }
        let start = self.trace.len().saturating_sub(max_lines);
        self.trace
            .iter()
            .skip(start)
            .cloned()
            .collect::<Vec<String>>()
    }

    pub fn framebuffer(&self) -> &[u8] {
        self.cpu.bus.ppu.framebuffer()
    }

    pub fn set_joy1_state(&mut self, state: u8) {
        self.cpu.bus.set_joy1_state(state);
    }

    pub fn read_cpu_mem(&self, addr: u16) -> u8 {
        self.cpu.bus.peek_u8(addr)
    }

    pub fn take_audio_samples(&mut self) -> Vec<f32> {
        self.cpu.bus.take_audio_samples()
    }

    pub fn apu_diagnose(&self) -> crate::apu::ApuDiag {
        self.cpu.bus.apu_diagnose()
    }

    pub fn scanline_states(&self) -> Vec<(u16, u8, u8, u8)> {
        self.cpu.bus.ppu.scanline_states_debug()
    }


    fn push_trace_line(&mut self) {
        if !self.trace_enabled {
            return;
        }
        let pc = self.cpu.pc;
        let op = self.cpu.bus.peek_u8(pc);
        let b1 = self.cpu.bus.peek_u8(pc.wrapping_add(1));
        let b2 = self.cpu.bus.peek_u8(pc.wrapping_add(2));
        let (mnemonic, mode) = opcode_info(op);
        let operand = format_operand(mode, pc, b1, b2);
        let line = format!(
            "${pc:04X}  {op:02X} {b1:02X} {b2:02X}  {mnemonic:>3} {operand:<10} A:{:02X} X:{:02X} Y:{:02X} P:{:02X} SP:{:02X} CYC:{}",
            self.cpu.a,
            self.cpu.x,
            self.cpu.y,
            self.cpu.p,
            self.cpu.sp,
            self.cpu.cycles
        );
        self.trace.push_back(line);
        while self.trace.len() > self.trace_capacity {
            self.trace.pop_front();
        }
    }
}

fn format_operand(mode: TraceAddrMode, pc: u16, b1: u8, b2: u8) -> String {
    let abs = ((b2 as u16) << 8) | (b1 as u16);
    match mode {
        TraceAddrMode::Imp => String::new(),
        TraceAddrMode::Acc => "A".to_string(),
        TraceAddrMode::Imm => format!("#${b1:02X}"),
        TraceAddrMode::Zp => format!("${b1:02X}"),
        TraceAddrMode::ZpX => format!("${b1:02X},X"),
        TraceAddrMode::ZpY => format!("${b1:02X},Y"),
        TraceAddrMode::Abs => format!("${abs:04X}"),
        TraceAddrMode::AbsX => format!("${abs:04X},X"),
        TraceAddrMode::AbsY => format!("${abs:04X},Y"),
        TraceAddrMode::Ind => format!("(${abs:04X})"),
        TraceAddrMode::IndX => format!("(${b1:02X},X)"),
        TraceAddrMode::IndY => format!("(${b1:02X}),Y"),
        TraceAddrMode::Rel => {
            let rel = b1 as i8 as i16;
            let target = ((pc as i16).wrapping_add(2).wrapping_add(rel)) as u16;
            format!("${target:04X}")
        }
    }
}

fn opcode_info(op: u8) -> (&'static str, TraceAddrMode) {
    match op {
        0xA9 => ("LDA", TraceAddrMode::Imm),
        0xA5 => ("LDA", TraceAddrMode::Zp),
        0xB5 => ("LDA", TraceAddrMode::ZpX),
        0xAD => ("LDA", TraceAddrMode::Abs),
        0xBD => ("LDA", TraceAddrMode::AbsX),
        0xB9 => ("LDA", TraceAddrMode::AbsY),
        0xA1 => ("LDA", TraceAddrMode::IndX),
        0xB1 => ("LDA", TraceAddrMode::IndY),
        0xA2 => ("LDX", TraceAddrMode::Imm),
        0xA6 => ("LDX", TraceAddrMode::Zp),
        0xB6 => ("LDX", TraceAddrMode::ZpY),
        0xAE => ("LDX", TraceAddrMode::Abs),
        0xBE => ("LDX", TraceAddrMode::AbsY),
        0xA0 => ("LDY", TraceAddrMode::Imm),
        0xA4 => ("LDY", TraceAddrMode::Zp),
        0xB4 => ("LDY", TraceAddrMode::ZpX),
        0xAC => ("LDY", TraceAddrMode::Abs),
        0xBC => ("LDY", TraceAddrMode::AbsX),
        0x85 => ("STA", TraceAddrMode::Zp),
        0x95 => ("STA", TraceAddrMode::ZpX),
        0x8D => ("STA", TraceAddrMode::Abs),
        0x9D => ("STA", TraceAddrMode::AbsX),
        0x99 => ("STA", TraceAddrMode::AbsY),
        0x81 => ("STA", TraceAddrMode::IndX),
        0x91 => ("STA", TraceAddrMode::IndY),
        0x86 => ("STX", TraceAddrMode::Zp),
        0x96 => ("STX", TraceAddrMode::ZpY),
        0x8E => ("STX", TraceAddrMode::Abs),
        0x84 => ("STY", TraceAddrMode::Zp),
        0x94 => ("STY", TraceAddrMode::ZpX),
        0x8C => ("STY", TraceAddrMode::Abs),
        0xAA => ("TAX", TraceAddrMode::Imp),
        0xA8 => ("TAY", TraceAddrMode::Imp),
        0x8A => ("TXA", TraceAddrMode::Imp),
        0x98 => ("TYA", TraceAddrMode::Imp),
        0xBA => ("TSX", TraceAddrMode::Imp),
        0x9A => ("TXS", TraceAddrMode::Imp),
        0x48 => ("PHA", TraceAddrMode::Imp),
        0x68 => ("PLA", TraceAddrMode::Imp),
        0x08 => ("PHP", TraceAddrMode::Imp),
        0x28 => ("PLP", TraceAddrMode::Imp),
        0x29 => ("AND", TraceAddrMode::Imm),
        0x25 => ("AND", TraceAddrMode::Zp),
        0x35 => ("AND", TraceAddrMode::ZpX),
        0x2D => ("AND", TraceAddrMode::Abs),
        0x3D => ("AND", TraceAddrMode::AbsX),
        0x39 => ("AND", TraceAddrMode::AbsY),
        0x21 => ("AND", TraceAddrMode::IndX),
        0x31 => ("AND", TraceAddrMode::IndY),
        0x09 => ("ORA", TraceAddrMode::Imm),
        0x05 => ("ORA", TraceAddrMode::Zp),
        0x15 => ("ORA", TraceAddrMode::ZpX),
        0x0D => ("ORA", TraceAddrMode::Abs),
        0x1D => ("ORA", TraceAddrMode::AbsX),
        0x19 => ("ORA", TraceAddrMode::AbsY),
        0x01 => ("ORA", TraceAddrMode::IndX),
        0x11 => ("ORA", TraceAddrMode::IndY),
        0x49 => ("EOR", TraceAddrMode::Imm),
        0x45 => ("EOR", TraceAddrMode::Zp),
        0x55 => ("EOR", TraceAddrMode::ZpX),
        0x4D => ("EOR", TraceAddrMode::Abs),
        0x5D => ("EOR", TraceAddrMode::AbsX),
        0x59 => ("EOR", TraceAddrMode::AbsY),
        0x41 => ("EOR", TraceAddrMode::IndX),
        0x51 => ("EOR", TraceAddrMode::IndY),
        0x24 => ("BIT", TraceAddrMode::Zp),
        0x2C => ("BIT", TraceAddrMode::Abs),
        0x69 => ("ADC", TraceAddrMode::Imm),
        0x65 => ("ADC", TraceAddrMode::Zp),
        0x75 => ("ADC", TraceAddrMode::ZpX),
        0x6D => ("ADC", TraceAddrMode::Abs),
        0x7D => ("ADC", TraceAddrMode::AbsX),
        0x79 => ("ADC", TraceAddrMode::AbsY),
        0x61 => ("ADC", TraceAddrMode::IndX),
        0x71 => ("ADC", TraceAddrMode::IndY),
        0xE9 | 0xEB => ("SBC", TraceAddrMode::Imm),
        0xE5 => ("SBC", TraceAddrMode::Zp),
        0xF5 => ("SBC", TraceAddrMode::ZpX),
        0xED => ("SBC", TraceAddrMode::Abs),
        0xFD => ("SBC", TraceAddrMode::AbsX),
        0xF9 => ("SBC", TraceAddrMode::AbsY),
        0xE1 => ("SBC", TraceAddrMode::IndX),
        0xF1 => ("SBC", TraceAddrMode::IndY),
        0xC9 => ("CMP", TraceAddrMode::Imm),
        0xC5 => ("CMP", TraceAddrMode::Zp),
        0xD5 => ("CMP", TraceAddrMode::ZpX),
        0xCD => ("CMP", TraceAddrMode::Abs),
        0xDD => ("CMP", TraceAddrMode::AbsX),
        0xD9 => ("CMP", TraceAddrMode::AbsY),
        0xC1 => ("CMP", TraceAddrMode::IndX),
        0xD1 => ("CMP", TraceAddrMode::IndY),
        0xE0 => ("CPX", TraceAddrMode::Imm),
        0xE4 => ("CPX", TraceAddrMode::Zp),
        0xEC => ("CPX", TraceAddrMode::Abs),
        0xC0 => ("CPY", TraceAddrMode::Imm),
        0xC4 => ("CPY", TraceAddrMode::Zp),
        0xCC => ("CPY", TraceAddrMode::Abs),
        0xE6 => ("INC", TraceAddrMode::Zp),
        0xF6 => ("INC", TraceAddrMode::ZpX),
        0xEE => ("INC", TraceAddrMode::Abs),
        0xFE => ("INC", TraceAddrMode::AbsX),
        0xC6 => ("DEC", TraceAddrMode::Zp),
        0xD6 => ("DEC", TraceAddrMode::ZpX),
        0xCE => ("DEC", TraceAddrMode::Abs),
        0xDE => ("DEC", TraceAddrMode::AbsX),
        0xE8 => ("INX", TraceAddrMode::Imp),
        0xC8 => ("INY", TraceAddrMode::Imp),
        0xCA => ("DEX", TraceAddrMode::Imp),
        0x88 => ("DEY", TraceAddrMode::Imp),
        0x0A => ("ASL", TraceAddrMode::Acc),
        0x06 => ("ASL", TraceAddrMode::Zp),
        0x16 => ("ASL", TraceAddrMode::ZpX),
        0x0E => ("ASL", TraceAddrMode::Abs),
        0x1E => ("ASL", TraceAddrMode::AbsX),
        0x4A => ("LSR", TraceAddrMode::Acc),
        0x46 => ("LSR", TraceAddrMode::Zp),
        0x56 => ("LSR", TraceAddrMode::ZpX),
        0x4E => ("LSR", TraceAddrMode::Abs),
        0x5E => ("LSR", TraceAddrMode::AbsX),
        0x2A => ("ROL", TraceAddrMode::Acc),
        0x26 => ("ROL", TraceAddrMode::Zp),
        0x36 => ("ROL", TraceAddrMode::ZpX),
        0x2E => ("ROL", TraceAddrMode::Abs),
        0x3E => ("ROL", TraceAddrMode::AbsX),
        0x6A => ("ROR", TraceAddrMode::Acc),
        0x66 => ("ROR", TraceAddrMode::Zp),
        0x76 => ("ROR", TraceAddrMode::ZpX),
        0x6E => ("ROR", TraceAddrMode::Abs),
        0x7E => ("ROR", TraceAddrMode::AbsX),
        0x4C => ("JMP", TraceAddrMode::Abs),
        0x6C => ("JMP", TraceAddrMode::Ind),
        0x20 => ("JSR", TraceAddrMode::Abs),
        0x60 => ("RTS", TraceAddrMode::Imp),
        0x40 => ("RTI", TraceAddrMode::Imp),
        0x00 => ("BRK", TraceAddrMode::Imp),
        0x10 => ("BPL", TraceAddrMode::Rel),
        0x30 => ("BMI", TraceAddrMode::Rel),
        0x50 => ("BVC", TraceAddrMode::Rel),
        0x70 => ("BVS", TraceAddrMode::Rel),
        0x90 => ("BCC", TraceAddrMode::Rel),
        0xB0 => ("BCS", TraceAddrMode::Rel),
        0xD0 => ("BNE", TraceAddrMode::Rel),
        0xF0 => ("BEQ", TraceAddrMode::Rel),
        0x18 => ("CLC", TraceAddrMode::Imp),
        0x38 => ("SEC", TraceAddrMode::Imp),
        0x58 => ("CLI", TraceAddrMode::Imp),
        0x78 => ("SEI", TraceAddrMode::Imp),
        0xB8 => ("CLV", TraceAddrMode::Imp),
        0xD8 => ("CLD", TraceAddrMode::Imp),
        0xF8 => ("SED", TraceAddrMode::Imp),
        0xEA => ("NOP", TraceAddrMode::Imp),
        _ => ("???", TraceAddrMode::Imp),
    }
}
