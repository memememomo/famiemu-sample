use crate::ines::Mirroring;

pub const WIDTH: usize = 256;
pub const HEIGHT: usize = 240;

const NES_PALETTE: [[u8; 3]; 64] = [
    [0x7C, 0x7C, 0x7C],
    [0x00, 0x00, 0xFC],
    [0x00, 0x00, 0xBC],
    [0x44, 0x28, 0xBC],
    [0x94, 0x00, 0x84],
    [0xA8, 0x00, 0x20],
    [0xA8, 0x10, 0x00],
    [0x88, 0x14, 0x00],
    [0x50, 0x30, 0x00],
    [0x00, 0x78, 0x00],
    [0x00, 0x68, 0x00],
    [0x00, 0x58, 0x00],
    [0x00, 0x40, 0x58],
    [0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00],
    [0xBC, 0xBC, 0xBC],
    [0x00, 0x78, 0xF8],
    [0x00, 0x58, 0xF8],
    [0x68, 0x44, 0xFC],
    [0xD8, 0x00, 0xCC],
    [0xE4, 0x00, 0x58],
    [0xF8, 0x38, 0x00],
    [0xE4, 0x5C, 0x10],
    [0xAC, 0x7C, 0x00],
    [0x00, 0xB8, 0x00],
    [0x00, 0xA8, 0x00],
    [0x00, 0xA8, 0x44],
    [0x00, 0x88, 0x88],
    [0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00],
    [0xF8, 0xF8, 0xF8],
    [0x3C, 0xBC, 0xFC],
    [0x68, 0x88, 0xFC],
    [0x98, 0x78, 0xF8],
    [0xF8, 0x78, 0xF8],
    [0xF8, 0x58, 0x98],
    [0xF8, 0x78, 0x58],
    [0xFC, 0xA0, 0x44],
    [0xF8, 0xB8, 0x00],
    [0xB8, 0xF8, 0x18],
    [0x58, 0xD8, 0x54],
    [0x58, 0xF8, 0x98],
    [0x00, 0xE8, 0xD8],
    [0x78, 0x78, 0x78],
    [0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00],
    [0xFC, 0xFC, 0xFC],
    [0xA4, 0xE4, 0xFC],
    [0xB8, 0xB8, 0xF8],
    [0xD8, 0xB8, 0xF8],
    [0xF8, 0xB8, 0xF8],
    [0xF8, 0xA4, 0xC0],
    [0xF0, 0xD0, 0xB0],
    [0xFC, 0xE0, 0xA8],
    [0xF8, 0xD8, 0x78],
    [0xD8, 0xF8, 0x78],
    [0xB8, 0xF8, 0xB8],
    [0xB8, 0xF8, 0xD8],
    [0x00, 0xFC, 0xFC],
    [0xF8, 0xD8, 0xF8],
    [0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00],
];

#[derive(Clone, Copy)]
struct ScanlineState {
    vram_addr: u16,
    fine_x: u8,
    ctrl: u8,
    mask: u8,
}

pub struct Ppu {
    chr: Vec<u8>,
    chr_is_ram: bool,
    mmc1_chr_banking: bool,
    mmc3_chr_banking: bool,
    cnrom_chr_banking: bool,
    chr_4k_mode: bool,
    mmc3_chr_1k_banks: [u8; 8],
    chr_8k_bank: u8,
    chr_bank0: u8,
    chr_bank1: u8,
    vram: [u8; 0x800],
    palette_ram: [u8; 32],
    oam: [u8; 256],

    ctrl: u8,
    mask: u8,
    status: u8,
    oam_addr: u8,
    vram_addr: u16,
    temp_addr: u16,
    fine_x: u8,
    write_toggle: bool,
    read_buffer: u8,

    cycle: usize,
    scanline: isize,
    odd_frame: bool,
    prerender_skip_armed: bool,
    nmi_line: bool,
    nmi_delay: u8,
    suppress_vblank: bool,
    suppress_vblank_nmi: bool,

    pub frame_ready: bool,
    pub nmi_pending: bool,
    pub nmi_defer_next_instruction: bool,
    framebuffer: Vec<u8>,
    mirroring: Mirroring,
    scanline_states: [ScanlineState; HEIGHT],
}

impl Ppu {
    pub fn new(chr: Vec<u8>, chr_is_ram: bool, mirroring: Mirroring, mapper: u8) -> Self {
        Self {
            chr,
            chr_is_ram,
            mmc1_chr_banking: mapper == 1,
            mmc3_chr_banking: mapper == 4,
            cnrom_chr_banking: mapper == 3,
            chr_4k_mode: false,
            mmc3_chr_1k_banks: [0; 8],
            chr_8k_bank: 0,
            chr_bank0: 0,
            chr_bank1: 1,
            vram: [0; 0x800],
            palette_ram: [0; 32],
            oam: [0; 256],
            ctrl: 0,
            mask: 0,
            status: 0,
            oam_addr: 0,
            vram_addr: 0,
            temp_addr: 0,
            fine_x: 0,
            write_toggle: false,
            read_buffer: 0,
            cycle: 0,
            scanline: 0,
            odd_frame: false,
            prerender_skip_armed: false,
            nmi_line: false,
            nmi_delay: 0,
            suppress_vblank: false,
            suppress_vblank_nmi: false,
            frame_ready: false,
            nmi_pending: false,
            nmi_defer_next_instruction: false,
            framebuffer: vec![0; WIDTH * HEIGHT * 4],
            mirroring,
            scanline_states: [ScanlineState { vram_addr: 0, fine_x: 0, ctrl: 0, mask: 0 }; HEIGHT],
        }
    }

    pub fn framebuffer(&self) -> &[u8] {
        &self.framebuffer
    }

    pub fn scanline_states_debug(&self) -> Vec<(u16, u8, u8, u8)> {
        self.scanline_states
            .iter()
            .map(|s| (s.vram_addr, s.fine_x, s.ctrl, s.mask))
            .collect()
    }

    pub fn scanline(&self) -> isize {
        self.scanline
    }

    pub fn cycle(&self) -> usize {
        self.cycle
    }

    pub fn rendering_enabled(&self) -> bool {
        self.mask & 0x18 != 0
    }

    /// MMC3 などが見る PPU バス bit12（$0000- vs $1000- パターンテーブル側）の、
    /// その PPU クロックに対する簡易モデル。
    ///
    /// NESdev「PPU rendering」の 8 ドット単位を参考に、各フェーズを
    /// NT/属性（$2xxx → A12=1）とパターン（$0xxx or $1xxx → A12=bg/sprite 設定）に分ける。
    /// ドット 257–320 のスプライト用パターンは、実機同様「次のスキャンライン」のスプライトをフェッチする。
    /// 8×16 のときは PPUCTRL bit3 にかかわらず、該当スロットのタイル番号 bit0 で $0000/$1000 を選ぶ。
    pub fn a12_high_at(&self, scanline: isize, cycle: usize) -> bool {
        if !self.rendering_enabled() {
            return false;
        }
        let visible_or_prerender = (0..=239).contains(&scanline) || scanline == 261;
        if !visible_or_prerender {
            return false;
        }

        let bg_high = self.ctrl & 0x10 != 0;
        let sprite_high = self.ctrl & 0x08 != 0;
        let sprite_height = if self.ctrl & 0x20 != 0 { 16i16 } else { 8i16 };

        // 背景フェッチ: dots 1-256, 321-336（dot 0 は未使用）
        if (1..=256).contains(&cycle) || (321..=336).contains(&cycle) {
            let phase = (cycle - 1) % 8;
            if phase < 4 {
                return true; // NT / 属性（$2xxx）
            }
            return bg_high; // パターン low/high（同じテーブル側）
        }

        // スプライト用パターン: dots 257-320（各スプライト 8 ドット）
        if (257..=320).contains(&cycle) {
            let sub = (cycle - 257) % 8;
            if sub < 4 {
                return true; // garbage NT（$2xxx）
            }
            let slot = (cycle - 257) / 8;
            if sprite_height == 8 {
                return sprite_high;
            }
            let Some(line) = Self::scanline_for_sprite_tile_fetches(scanline) else {
                return sprite_high;
            };
            let slots = self.oam_sprite_slots_for_scanline(line, sprite_height);
            let Some(oam_entry) = slots[slot] else {
                return sprite_high;
            };
            let tile = self.oam[oam_entry * 4 + 1];
            return (tile & 1) != 0;
        }
        if (337..=340).contains(&cycle) {
            // 行末の NT フェッチ（目的は不明だがバスは $2xxx 系）
            return true;
        }
        false
    }

    pub fn set_mmc1_chr_config(&mut self, chr_4k_mode: bool, chr_bank0: u8, chr_bank1: u8) {
        self.chr_4k_mode = chr_4k_mode;
        self.chr_bank0 = chr_bank0;
        self.chr_bank1 = chr_bank1;
    }

    pub fn set_chr_bank_8k(&mut self, chr_bank: u8) {
        self.chr_8k_bank = chr_bank;
    }

    pub fn set_mmc3_chr_banks(&mut self, banks: [u8; 8]) {
        self.mmc3_chr_1k_banks = banks;
    }

    pub fn set_mirroring(&mut self, mirroring: Mirroring) {
        self.mirroring = mirroring;
    }

    fn recapture_scanline_state(&mut self) {
        if (0..HEIGHT as isize).contains(&self.scanline) {
            let sl = self.scanline as usize;
            self.scanline_states[sl] = ScanlineState {
                vram_addr: self.vram_addr,
                fine_x: self.fine_x,
                ctrl: self.ctrl,
                mask: self.mask,
            };
        }
    }

    pub fn oam_dma_write(&mut self, bytes: &[u8; 256]) {
        for &byte in bytes {
            self.oam[self.oam_addr as usize] = byte;
            self.oam_addr = self.oam_addr.wrapping_add(1);
        }
    }

    pub fn cpu_read(&mut self, addr: u16) -> u8 {
        match addr & 7 {
            2 => {
                let status = self.status;
                self.status &= 0x7F;
                if self.scanline == 241 {
                    if self.cycle == 0 {
                        self.suppress_vblank = true;
                        self.suppress_vblank_nmi = true;
                    } else if self.cycle <= 2 {
                        self.suppress_vblank_nmi = true;
                    }
                }
                self.nmi_pending = false;
                self.nmi_delay = 0;
                self.update_nmi_line();
                self.write_toggle = false;
                status
            }
            4 => self.oam[self.oam_addr as usize],
            7 => {
                let addr = self.vram_addr;
                self.increment_vram_addr();
                if addr <= 0x3EFF {
                    let result = self.read_buffer;
                    self.read_buffer = self.ppu_read(addr);
                    result
                } else {
                    let result = self.ppu_read(addr);
                    self.read_buffer = self.ppu_read(addr.wrapping_sub(0x1000));
                    result
                }
            }
            _ => 0,
        }
    }

    pub fn cpu_write(&mut self, addr: u16, value: u8) {
        match addr & 7 {
            0 => {
                let old_nmi_enable = self.ctrl & 0x80 != 0;
                self.ctrl = value;
                self.temp_addr = (self.temp_addr & !0x0C00) | (((value as u16) & 0x03) << 10);
                let new_nmi_enable = self.ctrl & 0x80 != 0;
                if !old_nmi_enable && new_nmi_enable && (self.status & 0x80 != 0) {
                    self.nmi_delay = 2;
                    self.nmi_defer_next_instruction = true;
                }
                if old_nmi_enable && !new_nmi_enable {
                    self.nmi_pending = false;
                    self.nmi_delay = 0;
                    self.nmi_defer_next_instruction = false;
                }
                self.update_nmi_line();
            }
            1 => self.mask = value,
            3 => self.oam_addr = value,
            4 => {
                self.oam[self.oam_addr as usize] = value;
                self.oam_addr = self.oam_addr.wrapping_add(1);
            }
            5 => {
                if !self.write_toggle {
                    self.fine_x = value & 0x07;
                    self.temp_addr = (self.temp_addr & !0x001F) | ((value as u16 >> 3) & 0x001F);
                } else {
                    self.temp_addr = (self.temp_addr & !0x73E0)
                        | (((value as u16 >> 3) & 0x001F) << 5)
                        | (((value as u16) & 0x0007) << 12);
                }
                self.write_toggle = !self.write_toggle;
            }
            6 => {
                if !self.write_toggle {
                    self.temp_addr = (self.temp_addr & 0x00FF) | (((value as u16) & 0x3F) << 8);
                } else {
                    self.temp_addr = (self.temp_addr & 0x7F00) | value as u16;
                    self.vram_addr = self.temp_addr;
                    self.recapture_scanline_state();
                }
                self.write_toggle = !self.write_toggle;
            }
            7 => {
                self.ppu_write(self.vram_addr, value);
                self.increment_vram_addr();
            }
            _ => {}
        }
    }

    fn increment_vram_addr(&mut self) {
        let inc = if self.ctrl & 0x04 != 0 { 32 } else { 1 };
        self.vram_addr = self.vram_addr.wrapping_add(inc) & 0x3FFF;
    }

    fn update_nmi_line(&mut self) {
        let new_line = (self.status & 0x80 != 0) && (self.ctrl & 0x80 != 0);
        if new_line && !self.nmi_line {
            self.nmi_delay = 2;
        }
        if !new_line {
            self.nmi_delay = 0;
        }
        self.nmi_line = new_line;
    }

    fn mirror_vram_addr(&self, addr: u16) -> usize {
        let base = (addr as usize - 0x2000) & 0x0FFF;
        let table = base / 0x400;
        let offset = base & 0x3FF;

        match (self.mirroring, table) {
            (Mirroring::Vertical, 0 | 2) => offset,
            (Mirroring::Vertical, 1 | 3) => 0x400 + offset,
            (Mirroring::Horizontal, 0 | 1) => offset,
            (Mirroring::Horizontal, 2 | 3) => 0x400 + offset,
            _ => offset,
        }
    }

    fn mirror_palette_addr(addr: u16) -> usize {
        let mut idx = (addr as usize - 0x3F00) & 0x1F;
        if matches!(idx, 0x10 | 0x14 | 0x18 | 0x1C) {
            idx -= 0x10;
        }
        idx
    }

    fn ppu_read(&self, addr: u16) -> u8 {
        let addr = addr & 0x3FFF;
        match addr {
            0x0000..=0x1FFF => self.chr_read(addr),
            0x2000..=0x3EFF => {
                let mirrored = self.mirror_vram_addr(addr);
                self.vram[mirrored]
            }
            0x3F00..=0x3FFF => self.palette_ram[Self::mirror_palette_addr(addr)],
            _ => 0,
        }
    }

    fn ppu_write(&mut self, addr: u16, value: u8) {
        let addr = addr & 0x3FFF;
        match addr {
            0x0000..=0x1FFF => {
                if self.chr_is_ram {
                    let idx = self.chr_index(addr);
                    self.chr[idx] = value;
                }
            }
            0x2000..=0x3EFF => {
                let mirrored = self.mirror_vram_addr(addr);
                self.vram[mirrored] = value;
            }
            0x3F00..=0x3FFF => {
                let idx = Self::mirror_palette_addr(addr);
                self.palette_ram[idx] = value & 0x3F;
            }
            _ => {}
        }
    }

    pub fn step(&mut self, ppu_cycles: usize) {
        for _ in 0..ppu_cycles {
            self.tick_one_cycle();
        }
    }

    fn tick_one_cycle(&mut self) {
        // 次の可視行の BG フェッチ開始時点の v は、前世代行の dot 321 プリフェッチで
        // coarse X が進む前 — 少なくとも dot 320 終了時の値と一致する必要がある。
        // cycle 0 では v が既に 2 タイル分進んだ状態になっており、横スクロールがズレる。

        if self.scanline == 261 && self.cycle == 0 {
            self.prerender_skip_armed = self.odd_frame && (self.mask & 0x18 != 0);
        }

        if self.nmi_delay > 0 {
            self.nmi_delay -= 1;
            if self.nmi_delay == 0 && self.nmi_line {
                self.nmi_pending = true;
            }
        }

        if self.scanline == 241 && self.cycle == 1 {
            if !self.suppress_vblank {
                self.status |= 0x80;
            }
            self.suppress_vblank = false;
            if self.suppress_vblank_nmi {
                self.nmi_pending = false;
                self.nmi_delay = 0;
                self.nmi_line = false;
                self.suppress_vblank_nmi = false;
            } else {
                self.update_nmi_line();
            }
            self.render_background_frame();
            self.frame_ready = true;
        }

        if self.scanline == 261 && self.cycle == 1 {
            self.status &= !0xE0;
            self.update_nmi_line();
            self.frame_ready = false;
        }

        self.handle_vram_timing();

        if self.cycle == 320 && (self.mask & 0x18 != 0) {
            let next_sl: Option<usize> = match self.scanline {
                261 => Some(0),
                s if (0..=238).contains(&s) => Some((s + 1) as usize),
                _ => None,
            };
            if let Some(sl) = next_sl {
                self.scanline_states[sl] = ScanlineState {
                    vram_addr: self.vram_addr,
                    fine_x: self.fine_x,
                    ctrl: self.ctrl,
                    mask: self.mask,
                };
            }
        }

        if self.scanline == 261 && self.cycle == 339 && self.prerender_skip_armed {
            self.cycle = 0;
            self.scanline = 0;
            self.odd_frame = false;
            self.prerender_skip_armed = false;
            return;
        }

        self.cycle += 1;
        if self.cycle > 340 {
            self.cycle = 0;
            self.scanline += 1;
            if self.scanline > 261 {
                self.scanline = 0;
                self.odd_frame = !self.odd_frame;
            }
        }
    }

    fn handle_vram_timing(&mut self) {
        if self.mask & 0x18 == 0 {
            return;
        }

        let visible_or_prerender = (0..=239).contains(&self.scanline) || self.scanline == 261;
        if !visible_or_prerender {
            return;
        }

        if ((1..=256).contains(&self.cycle) || (321..=336).contains(&self.cycle))
            && self.cycle % 8 == 0
        {
            self.increment_coarse_x();
        }

        if self.cycle == 256 {
            self.increment_y();
        }

        if self.cycle == 257 {
            self.copy_horizontal_bits_from_t();
        }

        if self.scanline == 261 && (280..=304).contains(&self.cycle) {
            self.copy_vertical_bits_from_t();
        }
    }

    fn increment_coarse_x(&mut self) {
        if self.vram_addr & 0x001F == 31 {
            self.vram_addr &= !0x001F;
            self.vram_addr ^= 0x0400;
        } else {
            self.vram_addr = self.vram_addr.wrapping_add(1);
        }
    }

    fn increment_y(&mut self) {
        if self.vram_addr & 0x7000 != 0x7000 {
            self.vram_addr = self.vram_addr.wrapping_add(0x1000);
            return;
        }

        self.vram_addr &= !0x7000;
        let mut coarse_y = (self.vram_addr & 0x03E0) >> 5;
        if coarse_y == 29 {
            coarse_y = 0;
            self.vram_addr ^= 0x0800;
        } else if coarse_y == 31 {
            coarse_y = 0;
        } else {
            coarse_y += 1;
        }
        self.vram_addr = (self.vram_addr & !0x03E0) | (coarse_y << 5);
    }

    fn copy_horizontal_bits_from_t(&mut self) {
        self.vram_addr = (self.vram_addr & !0x041F) | (self.temp_addr & 0x041F);
    }

    fn copy_vertical_bits_from_t(&mut self) {
        self.vram_addr = (self.vram_addr & !0x7BE0) | (self.temp_addr & 0x7BE0);
    }

    fn render_background_frame(&mut self) {
        let backdrop = self.palette_ram[0] as usize & 0x3F;
        for y in 0..HEIGHT {
            for x in 0..WIDTH {
                self.write_rgb(x, y, backdrop);
            }
        }

        let mut bg_non_zero = vec![false; WIDTH * HEIGHT];
        let mut any_sprites = false;

        for y in 0..HEIGHT {
            let st = self.scanline_states[y];
            if st.mask & 0x10 != 0 {
                any_sprites = true;
            }
            if st.mask & 0x08 == 0 {
                continue;
            }

            let pattern_base = if st.ctrl & 0x10 != 0 { 0x1000usize } else { 0x0000usize };
            let fine_y = ((st.vram_addr >> 12) & 7) as usize;
            let coarse_y = ((st.vram_addr >> 5) & 0x1F) as usize;
            let nt_y = ((st.vram_addr >> 11) & 1) as usize;
            let coarse_x_start = (st.vram_addr & 0x1F) as usize;
            let nt_x_start = ((st.vram_addr >> 10) & 1) as usize;
            let fine_x_val = st.fine_x as usize;
            let show_left_bg = st.mask & 0x02 != 0;

            for x in 0..WIDTH {
                let total_x = coarse_x_start * 8 + fine_x_val + x;
                let nt_x = nt_x_start ^ ((total_x / 256) & 1);
                let local_x = total_x % 256;
                let coarse_x = local_x / 8;
                let fine_x_pixel = local_x & 7;

                let nt_index = (nt_x + nt_y * 2) & 3;
                let nt_base = 0x2000 + (nt_index as u16 * 0x400);

                let tile_addr = nt_base + (coarse_y as u16 * 32) + coarse_x as u16;
                let tile = self.ppu_read(tile_addr) as usize;

                let attr_addr =
                    nt_base + 0x03C0 + ((coarse_y / 4) as u16 * 8) + (coarse_x / 4) as u16;
                let attr = self.ppu_read(attr_addr);
                let shift = ((coarse_y & 0x02) << 1) | (coarse_x & 0x02);
                let palette_select = (attr >> shift) & 0x03;

                let tile_base = pattern_base + (tile * 16);
                let plane0 = self.chr_read((tile_base + fine_y) as u16);
                let plane1 = self.chr_read((tile_base + fine_y + 8) as u16);
                let bit = 7 - fine_x_pixel;
                let lo = (plane0 >> bit) & 1;
                let hi = (plane1 >> bit) & 1;
                let px = (hi << 1) | lo;

                if px != 0 && (x >= 8 || show_left_bg) {
                    bg_non_zero[y * WIDTH + x] = true;
                    let pal_addr = palette_select as usize * 4 + px as usize;
                    let palette_index = self.palette_ram[pal_addr & 0x1F] as usize & 0x3F;
                    self.write_rgb(x, y, palette_index);
                }
            }
        }

        if any_sprites {
            if self.render_sprites(&bg_non_zero) {
                self.status |= 0x20;
            }
        }
    }

    fn render_sprites(&mut self, bg_non_zero: &[bool]) -> bool {
        let sprite_height = if self.ctrl & 0x20 != 0 { 16 } else { 8 };
        let sprite_table_base = if self.ctrl & 0x08 != 0 {
            0x1000usize
        } else {
            0x0000usize
        };
        let show_left_sprites = self.mask & 0x04 != 0;
        let show_bg = self.mask & 0x08 != 0;
        let show_sprites = self.mask & 0x10 != 0;
        let show_left_bg = self.mask & 0x02 != 0;
        let mut overflow = false;

        // Per scanline sprite evaluation: only the first 8 sprites are rendered.
        let mut visible_rows = vec![vec![false; HEIGHT]; 64];
        for scanline in 0..HEIGHT as i16 {
            let mut count = 0;
            for i in 0..64 {
                let sprite_y = self.oam[i * 4];
                if self.sprite_in_range(scanline, sprite_y, sprite_height as i16) {
                    if count < 8 {
                        visible_rows[i][scanline as usize] = true;
                    }
                    count += 1;
                }
            }
            if self.sprite_overflow_bug_on_scanline(scanline, sprite_height as i16) {
                overflow = true;
            }
        }

        for i in (0..64).rev() {
            let oam_i = i * 4;
            let y = self.oam[oam_i] as i16 + 1;
            let tile = self.oam[oam_i + 1];
            let attr = self.oam[oam_i + 2];
            let x = self.oam[oam_i + 3] as i16;

            let palette_select = attr & 0x03;
            let behind_bg = attr & 0x20 != 0;
            let flip_h = attr & 0x40 != 0;
            let flip_v = attr & 0x80 != 0;

            for sy in 0..sprite_height {
                let py = y + sy as i16;
                if !(0..HEIGHT as i16).contains(&py) {
                    continue;
                }
                if !visible_rows[i][py as usize] {
                    continue;
                }

                let row_in_sprite = if flip_v { sprite_height - 1 - sy } else { sy };
                let (tile_index, fine_y, pattern_base) = if sprite_height == 16 {
                    let table_base = if tile & 1 != 0 {
                        0x1000usize
                    } else {
                        0x0000usize
                    };
                    let tile_pair = (tile & 0xFE) as usize;
                    if row_in_sprite < 8 {
                        (tile_pair, row_in_sprite as usize, table_base)
                    } else {
                        (tile_pair + 1, (row_in_sprite - 8) as usize, table_base)
                    }
                } else {
                    (tile as usize, row_in_sprite as usize, sprite_table_base)
                };

                let tile_base = pattern_base + tile_index * 16;
                let plane0 = self.chr_read((tile_base + fine_y) as u16);
                let plane1 = self.chr_read((tile_base + fine_y + 8) as u16);

                for sx in 0..8 {
                    let px = x + sx as i16;
                    if !(0..WIDTH as i16).contains(&px) {
                        continue;
                    }
                    if px < 8 && !show_left_sprites {
                        continue;
                    }

                    let bit = if flip_h { sx } else { 7 - sx };
                    let lo = (plane0 >> bit) & 1;
                    let hi = (plane1 >> bit) & 1;
                    let sprite_px = (hi << 1) | lo;
                    if sprite_px == 0 {
                        continue;
                    }

                    let idx = py as usize * WIDTH + px as usize;
                    if i == 0
                        && show_bg
                        && show_sprites
                        && px < 255
                        && bg_non_zero[idx]
                        && (px >= 8 || (show_left_bg && show_left_sprites))
                    {
                        self.status |= 0x40;
                    }

                    if behind_bg && bg_non_zero[idx] {
                        continue;
                    }

                    let pal_addr = 0x11 + (palette_select as usize * 4) + sprite_px as usize - 1;
                    let palette_index = self.palette_ram[pal_addr & 0x1F] as usize & 0x3F;
                    self.write_rgb(px as usize, py as usize, palette_index);
                }
            }
        }
        overflow
    }

    /// HBlank 後半（ドット 257–320）のスプライト用パターンが対象とするスキャンライン。
    fn scanline_for_sprite_tile_fetches(scanline: isize) -> Option<i16> {
        match scanline {
            261 => Some(0),
            s if (0..=239).contains(&s) => i16::try_from(s + 1).ok(),
            _ => None,
        }
    }

    /// OAM 番号順に、`scanline` に入る最初の 8 スプライトの OAM エントリ番号（0〜63）。
    fn oam_sprite_slots_for_scanline(&self, scanline: i16, sprite_height: i16) -> [Option<usize>; 8] {
        let mut slots = [None; 8];
        let mut count = 0usize;
        for i in 0..64 {
            let sprite_y = self.oam[i * 4];
            if self.sprite_in_range(scanline, sprite_y, sprite_height) {
                slots[count] = Some(i);
                count += 1;
                if count == 8 {
                    break;
                }
            }
        }
        slots
    }

    fn sprite_in_range(&self, scanline: i16, sprite_y: u8, sprite_height: i16) -> bool {
        let top = sprite_y as i16 + 1;
        scanline >= top && scanline < top + sprite_height
    }

    fn sprite_overflow_bug_on_scanline(&self, scanline: i16, sprite_height: i16) -> bool {
        let mut n = 0usize;
        let mut in_range_count = 0usize;

        while n < 64 {
            let y = self.oam[n * 4];
            if self.sprite_in_range(scanline, y, sprite_height) {
                if in_range_count < 8 {
                    in_range_count += 1;
                    n += 1;
                } else {
                    // Hardware bug approximation:
                    // after 8 sprites are found, evaluation can test Y-range against
                    // non-Y bytes due to m/n increment interaction.
                    let mut bug_n = n;
                    let mut m = 0usize;
                    while bug_n < 64 {
                        let candidate = self.oam[bug_n * 4 + m];
                        if self.sprite_in_range(scanline, candidate, sprite_height) {
                            return true;
                        }
                        m = (m + 1) & 0x03;
                        if m == 0 {
                            bug_n += 1;
                        }
                    }
                    return false;
                }
            } else {
                n += 1;
            }
        }

        false
    }

    fn write_rgb(&mut self, x: usize, y: usize, palette_index: usize) {
        let rgb = NES_PALETTE[palette_index & 0x3F];
        let i = (y * WIDTH + x) * 4;
        self.framebuffer[i] = rgb[0];
        self.framebuffer[i + 1] = rgb[1];
        self.framebuffer[i + 2] = rgb[2];
        self.framebuffer[i + 3] = 0xFF;
    }

    fn clear_frame(&mut self) {
        for px in self.framebuffer.chunks_exact_mut(4) {
            px[0] = 0;
            px[1] = 0;
            px[2] = 0;
            px[3] = 0xFF;
        }
    }

    fn chr_index(&self, addr: u16) -> usize {
        let a = (addr as usize) & 0x1FFF;
        if self.mmc3_chr_banking {
            let slot = a / 0x400;
            let offset = a & 0x3FF;
            let bank = self.mmc3_chr_1k_banks[slot] as usize;
            return (bank * 0x400 + offset) % self.chr.len();
        }

        if self.cnrom_chr_banking {
            return ((self.chr_8k_bank as usize) * 0x2000 + a) % self.chr.len();
        }

        if !self.mmc1_chr_banking {
            return a % self.chr.len();
        }

        if self.chr_4k_mode {
            if a < 0x1000 {
                ((self.chr_bank0 as usize) * 0x1000 + a) % self.chr.len()
            } else {
                ((self.chr_bank1 as usize) * 0x1000 + (a - 0x1000)) % self.chr.len()
            }
        } else {
            (((self.chr_bank0 as usize) & !1) * 0x1000 + a) % self.chr.len()
        }
    }

    fn chr_read(&self, addr: u16) -> u8 {
        self.chr[self.chr_index(addr)]
    }
}
