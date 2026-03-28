use crate::bus::Bus;

const FLAG_C: u8 = 0b0000_0001;
const FLAG_Z: u8 = 0b0000_0010;
const FLAG_I: u8 = 0b0000_0100;
const FLAG_D: u8 = 0b0000_1000;
const FLAG_B: u8 = 0b0001_0000;
const FLAG_U: u8 = 0b0010_0000;
const FLAG_V: u8 = 0b0100_0000;
const FLAG_N: u8 = 0b1000_0000;

#[derive(Clone, Copy)]
enum AddrMode {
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
}

pub struct Cpu {
    pub a: u8,
    pub x: u8,
    pub y: u8,
    pub sp: u8,
    pub pc: u16,
    pub p: u8,
    pub bus: Bus,
    pub cycles: u64,
    nmi_inhibit_once: bool,
}

impl Cpu {
    pub fn new(bus: Bus) -> Self {
        let mut cpu = Self {
            a: 0,
            x: 0,
            y: 0,
            sp: 0xFD,
            pc: 0,
            p: FLAG_U | FLAG_I,
            bus,
            cycles: 0,
            nmi_inhibit_once: false,
        };
        cpu.reset();
        cpu
    }

    pub fn reset(&mut self) {
        self.sp = 0xFD;
        self.p = FLAG_U | FLAG_I;
        self.pc = self.bus.read_u16(0xFFFC);
    }

    pub fn nmi(&mut self) {
        self.push_u16(self.pc);
        let mut p = self.p;
        p &= !FLAG_B;
        p |= FLAG_U;
        self.push_u8(p);
        self.set_flag(FLAG_I, true);
        self.pc = self.bus.read_u16(0xFFFA);
        self.tick(7);
    }

    pub fn irq(&mut self) {
        self.push_u16(self.pc);
        let mut p = self.p;
        p &= !FLAG_B;
        p |= FLAG_U;
        self.push_u8(p);
        self.set_flag(FLAG_I, true);
        self.pc = self.bus.read_u16(0xFFFE);
        self.tick(7);
    }

    pub fn step(&mut self) {
        if self.bus.has_cpu_stall() {
            self.cycles += 1;
            self.bus.step_cpu_stall_cycle();
            return;
        }

        if self.bus.take_nmi_defer_request() {
            self.nmi_inhibit_once = true;
        }

        if self.nmi_inhibit_once {
            self.nmi_inhibit_once = false;
        } else if self.bus.poll_nmi() {
            self.nmi();
        } else if !self.get_flag(FLAG_I) && self.bus.poll_irq() {
            self.irq();
        }

        let opcode = self.fetch_u8();

        match opcode {
            // Load/store
            0xA9 => self.lda(AddrMode::Imm),
            0xA5 => self.lda(AddrMode::Zp),
            0xB5 => self.lda(AddrMode::ZpX),
            0xAD => self.lda(AddrMode::Abs),
            0xBD => self.lda(AddrMode::AbsX),
            0xB9 => self.lda(AddrMode::AbsY),
            0xA1 => self.lda(AddrMode::IndX),
            0xB1 => self.lda(AddrMode::IndY),

            0xA2 => self.ldx(AddrMode::Imm),
            0xA6 => self.ldx(AddrMode::Zp),
            0xB6 => self.ldx(AddrMode::ZpY),
            0xAE => self.ldx(AddrMode::Abs),
            0xBE => self.ldx(AddrMode::AbsY),

            0xA0 => self.ldy(AddrMode::Imm),
            0xA4 => self.ldy(AddrMode::Zp),
            0xB4 => self.ldy(AddrMode::ZpX),
            0xAC => self.ldy(AddrMode::Abs),
            0xBC => self.ldy(AddrMode::AbsX),

            0x85 => self.sta(AddrMode::Zp),
            0x95 => self.sta(AddrMode::ZpX),
            0x8D => self.sta(AddrMode::Abs),
            0x9D => self.sta(AddrMode::AbsX),
            0x99 => self.sta(AddrMode::AbsY),
            0x81 => self.sta(AddrMode::IndX),
            0x91 => self.sta(AddrMode::IndY),

            0x86 => self.stx(AddrMode::Zp),
            0x96 => self.stx(AddrMode::ZpY),
            0x8E => self.stx(AddrMode::Abs),

            0x84 => self.sty(AddrMode::Zp),
            0x94 => self.sty(AddrMode::ZpX),
            0x8C => self.sty(AddrMode::Abs),

            // Transfer
            0xAA => self.tax(),
            0xA8 => self.tay(),
            0x8A => self.txa(),
            0x98 => self.tya(),
            0xBA => self.tsx(),
            0x9A => self.txs(),

            // Stack
            0x48 => self.pha(),
            0x68 => self.pla(),
            0x08 => self.php(),
            0x28 => self.plp(),

            // Logical
            0x29 => self.and(AddrMode::Imm),
            0x25 => self.and(AddrMode::Zp),
            0x35 => self.and(AddrMode::ZpX),
            0x2D => self.and(AddrMode::Abs),
            0x3D => self.and(AddrMode::AbsX),
            0x39 => self.and(AddrMode::AbsY),
            0x21 => self.and(AddrMode::IndX),
            0x31 => self.and(AddrMode::IndY),

            0x09 => self.ora(AddrMode::Imm),
            0x05 => self.ora(AddrMode::Zp),
            0x15 => self.ora(AddrMode::ZpX),
            0x0D => self.ora(AddrMode::Abs),
            0x1D => self.ora(AddrMode::AbsX),
            0x19 => self.ora(AddrMode::AbsY),
            0x01 => self.ora(AddrMode::IndX),
            0x11 => self.ora(AddrMode::IndY),

            0x49 => self.eor(AddrMode::Imm),
            0x45 => self.eor(AddrMode::Zp),
            0x55 => self.eor(AddrMode::ZpX),
            0x4D => self.eor(AddrMode::Abs),
            0x5D => self.eor(AddrMode::AbsX),
            0x59 => self.eor(AddrMode::AbsY),
            0x41 => self.eor(AddrMode::IndX),
            0x51 => self.eor(AddrMode::IndY),

            0x24 => self.bit(AddrMode::Zp),
            0x2C => self.bit(AddrMode::Abs),

            // Arithmetic
            0x69 => self.adc(AddrMode::Imm),
            0x65 => self.adc(AddrMode::Zp),
            0x75 => self.adc(AddrMode::ZpX),
            0x6D => self.adc(AddrMode::Abs),
            0x7D => self.adc(AddrMode::AbsX),
            0x79 => self.adc(AddrMode::AbsY),
            0x61 => self.adc(AddrMode::IndX),
            0x71 => self.adc(AddrMode::IndY),

            0xE9 | 0xEB => self.sbc(AddrMode::Imm),
            0xE5 => self.sbc(AddrMode::Zp),
            0xF5 => self.sbc(AddrMode::ZpX),
            0xED => self.sbc(AddrMode::Abs),
            0xFD => self.sbc(AddrMode::AbsX),
            0xF9 => self.sbc(AddrMode::AbsY),
            0xE1 => self.sbc(AddrMode::IndX),
            0xF1 => self.sbc(AddrMode::IndY),

            0xC9 => self.cmp(AddrMode::Imm),
            0xC5 => self.cmp(AddrMode::Zp),
            0xD5 => self.cmp(AddrMode::ZpX),
            0xCD => self.cmp(AddrMode::Abs),
            0xDD => self.cmp(AddrMode::AbsX),
            0xD9 => self.cmp(AddrMode::AbsY),
            0xC1 => self.cmp(AddrMode::IndX),
            0xD1 => self.cmp(AddrMode::IndY),

            0xE0 => self.cpx(AddrMode::Imm),
            0xE4 => self.cpx(AddrMode::Zp),
            0xEC => self.cpx(AddrMode::Abs),

            0xC0 => self.cpy(AddrMode::Imm),
            0xC4 => self.cpy(AddrMode::Zp),
            0xCC => self.cpy(AddrMode::Abs),

            // Inc/Dec
            0xE6 => self.inc(AddrMode::Zp),
            0xF6 => self.inc(AddrMode::ZpX),
            0xEE => self.inc(AddrMode::Abs),
            0xFE => self.inc(AddrMode::AbsX),

            0xC6 => self.dec(AddrMode::Zp),
            0xD6 => self.dec(AddrMode::ZpX),
            0xCE => self.dec(AddrMode::Abs),
            0xDE => self.dec(AddrMode::AbsX),

            0xE8 => self.inx(),
            0xC8 => self.iny(),
            0xCA => self.dex(),
            0x88 => self.dey(),

            // Shifts
            0x0A => self.asl(AddrMode::Acc),
            0x06 => self.asl(AddrMode::Zp),
            0x16 => self.asl(AddrMode::ZpX),
            0x0E => self.asl(AddrMode::Abs),
            0x1E => self.asl(AddrMode::AbsX),

            0x4A => self.lsr(AddrMode::Acc),
            0x46 => self.lsr(AddrMode::Zp),
            0x56 => self.lsr(AddrMode::ZpX),
            0x4E => self.lsr(AddrMode::Abs),
            0x5E => self.lsr(AddrMode::AbsX),

            0x2A => self.rol(AddrMode::Acc),
            0x26 => self.rol(AddrMode::Zp),
            0x36 => self.rol(AddrMode::ZpX),
            0x2E => self.rol(AddrMode::Abs),
            0x3E => self.rol(AddrMode::AbsX),

            0x6A => self.ror(AddrMode::Acc),
            0x66 => self.ror(AddrMode::Zp),
            0x76 => self.ror(AddrMode::ZpX),
            0x6E => self.ror(AddrMode::Abs),
            0x7E => self.ror(AddrMode::AbsX),

            // Jump/call
            0x4C => self.jmp(AddrMode::Abs),
            0x6C => self.jmp(AddrMode::Ind),
            0x20 => self.jsr(),
            0x60 => self.rts(),
            0x40 => self.rti(),
            0x00 => self.brk(),

            // Branch
            0x10 => self.branch(!self.get_flag(FLAG_N)),
            0x30 => self.branch(self.get_flag(FLAG_N)),
            0x50 => self.branch(!self.get_flag(FLAG_V)),
            0x70 => self.branch(self.get_flag(FLAG_V)),
            0x90 => self.branch(!self.get_flag(FLAG_C)),
            0xB0 => self.branch(self.get_flag(FLAG_C)),
            0xD0 => self.branch(!self.get_flag(FLAG_Z)),
            0xF0 => self.branch(self.get_flag(FLAG_Z)),

            // Flags
            0x18 => self.clc(),
            0x38 => self.sec(),
            0x58 => self.cli(),
            0x78 => self.sei(),
            0xB8 => self.clv(),
            0xD8 => self.cld(),
            0xF8 => self.sed(),

            // NOP
            0xEA => self.nop(),

            // Fallback for unimplemented unofficial opcodes.
            _ => self.nop(),
        }
    }

    fn tick(&mut self, cpu_cycles: usize) {
        self.cycles += cpu_cycles as u64;
        self.bus.step_timing(cpu_cycles);
    }

    fn fetch_u8(&mut self) -> u8 {
        let b = self.bus.read_u8(self.pc);
        self.pc = self.pc.wrapping_add(1);
        b
    }

    fn fetch_u16(&mut self) -> u16 {
        let lo = self.fetch_u8() as u16;
        let hi = self.fetch_u8() as u16;
        (hi << 8) | lo
    }

    fn set_zn(&mut self, value: u8) {
        self.set_flag(FLAG_Z, value == 0);
        self.set_flag(FLAG_N, value & 0x80 != 0);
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

    fn push_u8(&mut self, value: u8) {
        let addr = 0x0100 | self.sp as u16;
        self.bus.write_u8(addr, value);
        self.sp = self.sp.wrapping_sub(1);
    }

    fn pop_u8(&mut self) -> u8 {
        self.sp = self.sp.wrapping_add(1);
        let addr = 0x0100 | self.sp as u16;
        self.bus.read_u8(addr)
    }

    fn push_u16(&mut self, value: u16) {
        self.push_u8((value >> 8) as u8);
        self.push_u8(value as u8);
    }

    fn pop_u16(&mut self) -> u16 {
        let lo = self.pop_u8() as u16;
        let hi = self.pop_u8() as u16;
        (hi << 8) | lo
    }

    fn addr(&mut self, mode: AddrMode, page_cross_penalty: bool) -> u16 {
        match mode {
            AddrMode::Zp => self.fetch_u8() as u16,
            AddrMode::ZpX => self.fetch_u8().wrapping_add(self.x) as u16,
            AddrMode::ZpY => self.fetch_u8().wrapping_add(self.y) as u16,
            AddrMode::Abs => self.fetch_u16(),
            AddrMode::AbsX => {
                let base = self.fetch_u16();
                let addr = base.wrapping_add(self.x as u16);
                if page_cross_penalty && (base & 0xFF00 != addr & 0xFF00) {
                    self.tick(1);
                }
                addr
            }
            AddrMode::AbsY => {
                let base = self.fetch_u16();
                let addr = base.wrapping_add(self.y as u16);
                if page_cross_penalty && (base & 0xFF00 != addr & 0xFF00) {
                    self.tick(1);
                }
                addr
            }
            AddrMode::Ind => {
                let ptr = self.fetch_u16();
                self.bus.read_u16_bug(ptr)
            }
            AddrMode::IndX => {
                let zp = self.fetch_u8().wrapping_add(self.x);
                let lo = self.bus.read_u8(zp as u16) as u16;
                let hi = self.bus.read_u8(zp.wrapping_add(1) as u16) as u16;
                (hi << 8) | lo
            }
            AddrMode::IndY => {
                let zp = self.fetch_u8();
                let lo = self.bus.read_u8(zp as u16) as u16;
                let hi = self.bus.read_u8(zp.wrapping_add(1) as u16) as u16;
                let base = (hi << 8) | lo;
                let addr = base.wrapping_add(self.y as u16);
                if page_cross_penalty && (base & 0xFF00 != addr & 0xFF00) {
                    self.tick(1);
                }
                addr
            }
            _ => 0,
        }
    }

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
            AddrMode::ZpY => 4,
            AddrMode::Abs => 4,
            AddrMode::AbsY => 4,
            _ => 2,
        });
    }

    fn ldy(&mut self, mode: AddrMode) {
        self.y = self.read_mode(mode);
        self.set_zn(self.y);
        self.tick(match mode {
            AddrMode::Imm => 2,
            AddrMode::Zp => 3,
            AddrMode::ZpX => 4,
            AddrMode::Abs => 4,
            AddrMode::AbsX => 4,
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
        self.tick_logic_cycles(mode);
    }

    fn ora(&mut self, mode: AddrMode) {
        self.a |= self.read_mode(mode);
        self.set_zn(self.a);
        self.tick_logic_cycles(mode);
    }

    fn eor(&mut self, mode: AddrMode) {
        self.a ^= self.read_mode(mode);
        self.set_zn(self.a);
        self.tick_logic_cycles(mode);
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

    fn adc(&mut self, mode: AddrMode) {
        let value = self.read_mode(mode);
        let carry = self.get_flag(FLAG_C) as u16;
        let sum = self.a as u16 + value as u16 + carry;
        let result = sum as u8;

        self.set_flag(FLAG_C, sum > 0xFF);
        self.set_flag(FLAG_V, (!(self.a ^ value) & (self.a ^ result) & 0x80) != 0);
        self.a = result;
        self.set_zn(self.a);
        self.tick_logic_cycles(mode);
    }

    fn sbc(&mut self, mode: AddrMode) {
        let value = self.read_mode(mode) ^ 0xFF;
        let carry = self.get_flag(FLAG_C) as u16;
        let sum = self.a as u16 + value as u16 + carry;
        let result = sum as u8;

        self.set_flag(FLAG_C, sum > 0xFF);
        self.set_flag(FLAG_V, (!(self.a ^ value) & (self.a ^ result) & 0x80) != 0);
        self.a = result;
        self.set_zn(self.a);
        self.tick_logic_cycles(mode);
    }

    fn cmp_impl(&mut self, reg: u8, value: u8) {
        let res = reg.wrapping_sub(value);
        self.set_flag(FLAG_C, reg >= value);
        self.set_zn(res);
    }

    fn cmp(&mut self, mode: AddrMode) {
        let v = self.read_mode(mode);
        self.cmp_impl(self.a, v);
        self.tick_logic_cycles(mode);
    }

    fn cpx(&mut self, mode: AddrMode) {
        let v = self.read_mode(mode);
        self.cmp_impl(self.x, v);
        self.tick(match mode {
            AddrMode::Imm => 2,
            AddrMode::Zp => 3,
            AddrMode::Abs => 4,
            _ => 2,
        });
    }

    fn cpy(&mut self, mode: AddrMode) {
        let v = self.read_mode(mode);
        self.cmp_impl(self.y, v);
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
        self.set_zn(v);
        self.tick(match mode {
            AddrMode::Zp => 5,
            AddrMode::ZpX => 6,
            AddrMode::Abs => 6,
            AddrMode::AbsX => 7,
            _ => 5,
        });
    }

    fn dec(&mut self, mode: AddrMode) {
        let addr = self.addr(mode, false);
        let v = self.bus.read_u8(addr).wrapping_sub(1);
        self.bus.write_u8(addr, v);
        self.set_zn(v);
        self.tick(match mode {
            AddrMode::Zp => 5,
            AddrMode::ZpX => 6,
            AddrMode::Abs => 6,
            AddrMode::AbsX => 7,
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

    fn asl(&mut self, mode: AddrMode) {
        match mode {
            AddrMode::Acc => {
                self.set_flag(FLAG_C, self.a & 0x80 != 0);
                self.a <<= 1;
                self.set_zn(self.a);
                self.tick(2);
            }
            _ => {
                let addr = self.addr(mode, false);
                let mut v = self.bus.read_u8(addr);
                self.set_flag(FLAG_C, v & 0x80 != 0);
                v <<= 1;
                self.bus.write_u8(addr, v);
                self.set_zn(v);
                self.tick_shift_cycles(mode);
            }
        }
    }

    fn lsr(&mut self, mode: AddrMode) {
        match mode {
            AddrMode::Acc => {
                self.set_flag(FLAG_C, self.a & 1 != 0);
                self.a >>= 1;
                self.set_zn(self.a);
                self.tick(2);
            }
            _ => {
                let addr = self.addr(mode, false);
                let mut v = self.bus.read_u8(addr);
                self.set_flag(FLAG_C, v & 1 != 0);
                v >>= 1;
                self.bus.write_u8(addr, v);
                self.set_zn(v);
                self.tick_shift_cycles(mode);
            }
        }
    }

    fn rol(&mut self, mode: AddrMode) {
        match mode {
            AddrMode::Acc => {
                let carry = self.get_flag(FLAG_C) as u8;
                self.set_flag(FLAG_C, self.a & 0x80 != 0);
                self.a = (self.a << 1) | carry;
                self.set_zn(self.a);
                self.tick(2);
            }
            _ => {
                let addr = self.addr(mode, false);
                let mut v = self.bus.read_u8(addr);
                let carry = self.get_flag(FLAG_C) as u8;
                self.set_flag(FLAG_C, v & 0x80 != 0);
                v = (v << 1) | carry;
                self.bus.write_u8(addr, v);
                self.set_zn(v);
                self.tick_shift_cycles(mode);
            }
        }
    }

    fn ror(&mut self, mode: AddrMode) {
        match mode {
            AddrMode::Acc => {
                let carry = (self.get_flag(FLAG_C) as u8) << 7;
                self.set_flag(FLAG_C, self.a & 1 != 0);
                self.a = (self.a >> 1) | carry;
                self.set_zn(self.a);
                self.tick(2);
            }
            _ => {
                let addr = self.addr(mode, false);
                let mut v = self.bus.read_u8(addr);
                let carry = (self.get_flag(FLAG_C) as u8) << 7;
                self.set_flag(FLAG_C, v & 1 != 0);
                v = (v >> 1) | carry;
                self.bus.write_u8(addr, v);
                self.set_zn(v);
                self.tick_shift_cycles(mode);
            }
        }
    }

    fn jmp(&mut self, mode: AddrMode) {
        self.pc = self.addr(mode, false);
        self.tick(3);
    }

    fn jsr(&mut self) {
        let addr = self.fetch_u16();
        self.push_u16(self.pc.wrapping_sub(1));
        self.pc = addr;
        self.tick(6);
    }

    fn rts(&mut self) {
        self.pc = self.pop_u16().wrapping_add(1);
        self.tick(6);
    }

    fn rti(&mut self) {
        self.p = (self.pop_u8() | FLAG_U) & !FLAG_B;
        self.pc = self.pop_u16();
        self.tick(6);
    }

    fn brk(&mut self) {
        self.pc = self.pc.wrapping_add(1);
        self.push_u16(self.pc);
        self.push_u8(self.p | FLAG_B | FLAG_U);
        self.set_flag(FLAG_I, true);
        self.pc = self.bus.read_u16(0xFFFE);
        self.tick(7);
    }

    fn branch(&mut self, cond: bool) {
        let offset = self.fetch_u8() as i8;
        if cond {
            let old = self.pc;
            self.pc = self.pc.wrapping_add(offset as u16);
            self.tick(1);
            if old & 0xFF00 != self.pc & 0xFF00 {
                self.tick(1);
            }
        }
        self.tick(2);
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

    fn clv(&mut self) {
        self.set_flag(FLAG_V, false);
        self.tick(2);
    }

    fn cld(&mut self) {
        self.set_flag(FLAG_D, false);
        self.tick(2);
    }

    fn sed(&mut self) {
        self.set_flag(FLAG_D, true);
        self.tick(2);
    }

    fn nop(&mut self) {
        self.tick(2);
    }

    fn tick_logic_cycles(&mut self, mode: AddrMode) {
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

    fn tick_shift_cycles(&mut self, mode: AddrMode) {
        self.tick(match mode {
            AddrMode::Zp => 5,
            AddrMode::ZpX => 6,
            AddrMode::Abs => 6,
            AddrMode::AbsX => 7,
            _ => 5,
        });
    }
}
