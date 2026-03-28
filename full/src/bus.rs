use crate::apu::Apu;
use crate::ines::{Mirroring, Rom};
use crate::ppu::Ppu;
use std::collections::VecDeque;

struct Mmc1 {
    shift: u8,
    control: u8,
    chr_bank0: u8,
    chr_bank1: u8,
    prg_bank: u8,
}

impl Mmc1 {
    fn new() -> Self {
        Self {
            shift: 0x10,
            control: 0x0C,
            chr_bank0: 0,
            chr_bank1: 1,
            prg_bank: 0,
        }
    }

    fn write(&mut self, addr: u16, value: u8) -> bool {
        if value & 0x80 != 0 {
            self.shift = 0x10;
            self.control |= 0x0C;
            return true;
        }

        let complete = self.shift & 1 != 0;
        self.shift >>= 1;
        self.shift |= (value & 1) << 4;

        if complete {
            let data = self.shift & 0x1F;
            match addr {
                0x8000..=0x9FFF => self.control = data,
                0xA000..=0xBFFF => self.chr_bank0 = data,
                0xC000..=0xDFFF => self.chr_bank1 = data,
                0xE000..=0xFFFF => self.prg_bank = data,
                _ => {}
            }
            self.shift = 0x10;
            true
        } else {
            false
        }
    }

    fn chr_4k_mode(&self) -> bool {
        self.control & 0x10 != 0
    }

    fn prg_mode(&self) -> u8 {
        (self.control >> 2) & 0x03
    }

    fn mirroring(&self) -> Option<Mirroring> {
        match self.control & 0x03 {
            2 => Some(Mirroring::Vertical),
            3 => Some(Mirroring::Horizontal),
            _ => None,
        }
    }
}

struct Mmc3 {
    bank_select: u8,
    bank_regs: [u8; 8],
    prg_mode: bool,
    chr_invert: bool,
    irq_latch: u8,
    irq_counter: u8,
    irq_reload: bool,
    irq_enabled: bool,
    prg_ram_enable: bool,
    prg_ram_write_protect: bool,
}

impl Mmc3 {
    fn new() -> Self {
        Self {
            bank_select: 0,
            bank_regs: [0; 8],
            prg_mode: false,
            chr_invert: false,
            irq_latch: 0,
            irq_counter: 0,
            irq_reload: false,
            irq_enabled: false,
            prg_ram_enable: true,
            prg_ram_write_protect: false,
        }
    }

    fn write(&mut self, addr: u16, value: u8) {
        match addr {
            0x8000..=0x9FFF => {
                if addr & 1 == 0 {
                    self.bank_select = value & 0x07;
                    self.prg_mode = value & 0x40 != 0;
                    self.chr_invert = value & 0x80 != 0;
                } else {
                    self.bank_regs[self.bank_select as usize] = value;
                }
            }
            0xA000..=0xBFFF => {
                if addr & 1 != 0 {
                    self.prg_ram_write_protect = value & 0x40 != 0;
                    self.prg_ram_enable = value & 0x80 != 0;
                }
            }
            0xC000..=0xDFFF => {
                if addr & 1 == 0 {
                    self.irq_latch = value;
                } else {
                    self.irq_reload = true;
                }
            }
            0xE000..=0xFFFF => {
                if addr & 1 == 0 {
                    self.irq_enabled = false;
                } else {
                    self.irq_enabled = true;
                }
            }
            _ => {}
        }
    }

    fn chr_map_1k(&self) -> [u8; 8] {
        let r0 = self.bank_regs[0] & 0xFE;
        let r1 = self.bank_regs[1] & 0xFE;
        let r2 = self.bank_regs[2];
        let r3 = self.bank_regs[3];
        let r4 = self.bank_regs[4];
        let r5 = self.bank_regs[5];

        if !self.chr_invert {
            [r0, r0 + 1, r1, r1 + 1, r2, r3, r4, r5]
        } else {
            [r2, r3, r4, r5, r0, r0 + 1, r1, r1 + 1]
        }
    }
}

pub struct Bus {
    ram: [u8; 2048],
    prg_ram: [u8; 8192],
    pub ppu: Ppu,
    apu: Apu,
    prg_rom: Vec<u8>,
    mapper: u8,
    mmc1: Option<Mmc1>,
    mmc3: Option<Mmc3>,
    irq_pending: bool,
    uxrom_bank: u8,
    joy1_state: u8,
    joy1_shift: u8,
    joy_strobe: bool,
    ppu_mask_queue: VecDeque<(u8, u8)>,
    cpu_stall_cycles: u16,
    cpu_cycle_odd: bool,
}

impl Bus {
    pub fn new(rom: Rom) -> Self {
        let mut ppu = Ppu::new(rom.chr_rom, rom.chr_is_ram, rom.mirroring, rom.mapper);
        let mut mmc1 = None;
        let mut mmc3 = None;

        if rom.mapper == 1 {
            mmc1 = Some(Mmc1::new());
            ppu.set_mmc1_chr_config(false, 0, 1);
        } else if rom.mapper == 3 {
            ppu.set_chr_bank_8k(0);
        } else if rom.mapper == 4 {
            let m = Mmc3::new();
            ppu.set_mmc3_chr_banks(m.chr_map_1k());
            mmc3 = Some(m);
        }

        Self {
            ram: [0; 2048],
            prg_ram: [0; 8192],
            ppu,
            apu: Apu::new(),
            prg_rom: rom.prg_rom,
            mapper: rom.mapper,
            mmc1,
            mmc3,
            irq_pending: false,
            uxrom_bank: 0,
            joy1_state: 0,
            joy1_shift: 0,
            joy_strobe: false,
            ppu_mask_queue: VecDeque::new(),
            cpu_stall_cycles: 0,
            cpu_cycle_odd: false,
        }
    }

    pub fn set_joy1_state(&mut self, state: u8) {
        self.joy1_state = state;
        if self.joy_strobe {
            self.joy1_shift = self.joy1_state;
        }
    }

    pub fn poll_nmi(&mut self) -> bool {
        if self.ppu.nmi_pending {
            self.ppu.nmi_pending = false;
            true
        } else {
            false
        }
    }

    pub fn poll_irq(&mut self) -> bool {
        let mapper_irq = if self.irq_pending {
            self.irq_pending = false;
            true
        } else {
            false
        };
        mapper_irq || self.apu.poll_irq()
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

    pub fn take_nmi_defer_request(&mut self) -> bool {
        if self.ppu.nmi_defer_next_instruction {
            self.ppu.nmi_defer_next_instruction = false;
            true
        } else {
            false
        }
    }

    pub fn read_u8(&mut self, addr: u16) -> u8 {
        match addr {
            0x0000..=0x1FFF => self.ram[(addr as usize) & 0x07FF],
            0x2000..=0x3FFF => self.ppu.cpu_read(0x2000 + (addr & 7)),
            0x6000..=0x7FFF => {
                if self.mapper == 4 {
                    if let Some(mmc3) = &self.mmc3 {
                        if !mmc3.prg_ram_enable {
                            return 0xFF;
                        }
                    }
                }
                self.prg_ram[(addr as usize) - 0x6000]
            }
            0x4015 => self.apu.read_status(),
            0x4016 => {
                let value = self.joy1_shift & 1;
                if !self.joy_strobe {
                    self.joy1_shift >>= 1;
                }
                value | 0x40
            }
            0x8000..=0xFFFF => self.read_prg(addr),
            _ => 0,
        }
    }

    pub fn write_u8(&mut self, addr: u16, value: u8) {
        match addr {
            0x0000..=0x1FFF => self.ram[(addr as usize) & 0x07FF] = value,
            0x2000..=0x3FFF => {
                let reg = 0x2000 + (addr & 7);
                if reg == 0x2001 {
                    if self.ppu.scanline() == 261 {
                        self.ppu.cpu_write(reg, value);
                    } else {
                        self.ppu_mask_queue.push_back((value, 2));
                    }
                } else {
                    self.ppu.cpu_write(reg, value);
                }
            }
            0x6000..=0x7FFF => {
                if self.mapper == 4 {
                    if let Some(mmc3) = &self.mmc3 {
                        if !mmc3.prg_ram_enable || mmc3.prg_ram_write_protect {
                            return;
                        }
                    }
                }
                self.prg_ram[(addr as usize) - 0x6000] = value;
            }
            0x4014 => self.oam_dma(value),
            0x4000..=0x4013 | 0x4015 | 0x4017 => self.apu.write(addr, value),
            0x4016 => {
                self.joy_strobe = value & 1 != 0;
                if self.joy_strobe {
                    self.joy1_shift = self.joy1_state;
                }
            }
            0x8000..=0xFFFF => self.write_mapper(addr, value),
            _ => {}
        }
    }

    fn write_mapper(&mut self, addr: u16, value: u8) {
        match self.mapper {
            1 => {
                if let Some(mmc1) = self.mmc1.as_mut() {
                    let changed = mmc1.write(addr, value);
                    if changed {
                        self.ppu.set_mmc1_chr_config(
                            mmc1.chr_4k_mode(),
                            mmc1.chr_bank0,
                            mmc1.chr_bank1,
                        );
                        if let Some(mirroring) = mmc1.mirroring() {
                            self.ppu.set_mirroring(mirroring);
                        }
                    }
                }
            }
            2 => self.uxrom_bank = value & 0x0F,
            3 => self.ppu.set_chr_bank_8k(value & 0x03),
            4 => {
                if let Some(mmc3) = self.mmc3.as_mut() {
                    mmc3.write(addr, value);
                    self.ppu.set_mmc3_chr_banks(mmc3.chr_map_1k());
                    if (0xA000..=0xBFFF).contains(&addr) && addr & 1 == 0 {
                        if value & 1 == 0 {
                            self.ppu.set_mirroring(Mirroring::Vertical);
                        } else {
                            self.ppu.set_mirroring(Mirroring::Horizontal);
                        }
                    }
                    if (0xE000..=0xFFFF).contains(&addr) && addr & 1 == 0 {
                        self.irq_pending = false;
                    }
                }
            }
            _ => {}
        }
    }

    fn oam_dma(&mut self, high: u8) {
        let base = (high as u16) << 8;
        let mut page = [0u8; 256];
        for (i, slot) in page.iter_mut().enumerate() {
            *slot = self.read_u8(base.wrapping_add(i as u16));
        }
        self.ppu.oam_dma_write(&page);
        // OAM DMA consumes 513 or 514 CPU cycles depending on alignment.
        let dma_cycles = if self.cpu_cycle_odd { 514 } else { 513 };
        self.cpu_stall_cycles = self.cpu_stall_cycles.saturating_add(dma_cycles);
    }

    pub fn step_timing(&mut self, cpu_cycles: usize) {
        for _ in 0..cpu_cycles {
            self.flush_ppu_mask_queue();
            if let Some(addr) = self.apu.dmc_request_addr() {
                let byte = self.read_u8(addr);
                self.apu.dmc_supply_sample(byte);
                self.cpu_stall_cycles = self.cpu_stall_cycles.saturating_add(4);
            }
            self.apu.step(1);
            for _ in 0..3 {
                let scanline = self.ppu.scanline();
                let cycle = self.ppu.cycle();
                self.ppu.step(1);
                self.clock_mmc3_irq(scanline, cycle);
            }
            self.cpu_cycle_odd = !self.cpu_cycle_odd;
        }
    }

    fn flush_ppu_mask_queue(&mut self) {
        let mut n = self.ppu_mask_queue.len();
        while n > 0 {
            n -= 1;
            if let Some((value, delay)) = self.ppu_mask_queue.pop_front() {
                if delay == 0 {
                    self.ppu.cpu_write(0x2001, value);
                } else {
                    self.ppu_mask_queue.push_back((value, delay - 1));
                }
            }
        }
    }

    fn read_prg(&self, addr: u16) -> u8 {
        match self.mapper {
            1 => return self.read_prg_mmc1(addr),
            2 => return self.read_prg_uxrom(addr),
            4 => return self.read_prg_mmc3(addr),
            _ => {}
        }

        let mut idx = (addr - 0x8000) as usize;
        if self.prg_rom.len() == 0x4000 {
            idx &= 0x3FFF;
        }
        self.prg_rom[idx % self.prg_rom.len()]
    }

    fn read_prg_mmc1(&self, addr: u16) -> u8 {
        let mmc1 = match &self.mmc1 {
            Some(v) => v,
            None => return 0,
        };

        let bank_count = (self.prg_rom.len() / 0x4000).max(1);
        let offset = match mmc1.prg_mode() {
            0 | 1 => {
                let bank32 =
                    ((mmc1.prg_bank & 0x0E) as usize / 2) % ((self.prg_rom.len() / 0x8000).max(1));
                bank32 * 0x8000 + (addr as usize - 0x8000)
            }
            2 => {
                if addr < 0xC000 {
                    addr as usize - 0x8000
                } else {
                    let bank = (mmc1.prg_bank as usize) % bank_count;
                    bank * 0x4000 + (addr as usize - 0xC000)
                }
            }
            _ => {
                if addr < 0xC000 {
                    let bank = (mmc1.prg_bank as usize) % bank_count;
                    bank * 0x4000 + (addr as usize - 0x8000)
                } else {
                    (bank_count - 1) * 0x4000 + (addr as usize - 0xC000)
                }
            }
        };

        self.prg_rom[offset % self.prg_rom.len()]
    }

    fn read_prg_uxrom(&self, addr: u16) -> u8 {
        let bank_count = (self.prg_rom.len() / 0x4000).max(1);
        let offset = if addr < 0xC000 {
            let bank = (self.uxrom_bank as usize) % bank_count;
            bank * 0x4000 + (addr as usize - 0x8000)
        } else {
            (bank_count - 1) * 0x4000 + (addr as usize - 0xC000)
        };
        self.prg_rom[offset % self.prg_rom.len()]
    }

    fn read_prg_mmc3(&self, addr: u16) -> u8 {
        let mmc3 = match &self.mmc3 {
            Some(v) => v,
            None => return 0,
        };

        let banks_8k = (self.prg_rom.len() / 0x2000).max(1);
        let last = banks_8k - 1;
        let last2 = banks_8k.saturating_sub(2);

        let r6 = (mmc3.bank_regs[6] as usize) % banks_8k;
        let r7 = (mmc3.bank_regs[7] as usize) % banks_8k;

        let slot_bank = if !mmc3.prg_mode {
            match addr {
                0x8000..=0x9FFF => r6,
                0xA000..=0xBFFF => r7,
                0xC000..=0xDFFF => last2,
                _ => last,
            }
        } else {
            match addr {
                0x8000..=0x9FFF => last2,
                0xA000..=0xBFFF => r7,
                0xC000..=0xDFFF => r6,
                _ => last,
            }
        };

        let offset = slot_bank * 0x2000 + ((addr as usize) & 0x1FFF);
        self.prg_rom[offset % self.prg_rom.len()]
    }

    pub fn read_u16(&mut self, addr: u16) -> u16 {
        let lo = self.read_u8(addr) as u16;
        let hi = self.read_u8(addr.wrapping_add(1)) as u16;
        (hi << 8) | lo
    }

    pub fn read_u16_bug(&mut self, addr: u16) -> u16 {
        let lo = self.read_u8(addr) as u16;
        let hi_addr = (addr & 0xFF00) | (addr.wrapping_add(1) & 0x00FF);
        let hi = self.read_u8(hi_addr) as u16;
        (hi << 8) | lo
    }

    pub fn peek_u8(&self, addr: u16) -> u8 {
        match addr {
            0x0000..=0x1FFF => self.ram[(addr as usize) & 0x07FF],
            0x6000..=0x7FFF => self.prg_ram[(addr as usize) - 0x6000],
            0x8000..=0xFFFF => self.read_prg(addr),
            _ => 0,
        }
    }

    pub fn take_audio_samples(&mut self) -> Vec<f32> {
        self.apu.take_samples()
    }

    pub fn apu_diagnose(&self) -> crate::apu::ApuDiag {
        self.apu.diagnose()
    }

    fn clock_mmc3_irq(&mut self, scanline: isize, cycle: usize) {
        if self.mapper != 4 {
            return;
        }
        let visible_or_prerender = (0..=239).contains(&scanline) || scanline == 261;
        if !visible_or_prerender || cycle != 260 {
            return;
        }
        if !self.ppu.rendering_enabled() {
            return;
        }

        if let Some(mmc3) = self.mmc3.as_mut() {
            if mmc3.irq_counter == 0 || mmc3.irq_reload {
                mmc3.irq_counter = mmc3.irq_latch;
                mmc3.irq_reload = false;
            } else {
                mmc3.irq_counter = mmc3.irq_counter.wrapping_sub(1);
            }
            if mmc3.irq_counter == 0 && mmc3.irq_enabled {
                self.irq_pending = true;
            }
        }
    }
}
