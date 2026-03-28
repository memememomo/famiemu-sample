const CPU_HZ: u32 = 1_789_773;
const SAMPLE_RATE: u32 = 44_100;

const DUTY_TABLE: [[u8; 8]; 4] = [
    [0, 1, 0, 0, 0, 0, 0, 0],
    [0, 1, 1, 0, 0, 0, 0, 0],
    [0, 1, 1, 1, 1, 0, 0, 0],
    [1, 0, 0, 1, 1, 1, 1, 1],
];

const TRI_TABLE: [u8; 32] = [
    15, 14, 13, 12, 11, 10, 9, 8, 7, 6, 5, 4, 3, 2, 1, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12,
    13, 14, 15,
];

const NOISE_PERIOD_TABLE: [u16; 16] = [
    4, 8, 16, 32, 64, 96, 128, 160, 202, 254, 380, 508, 762, 1016, 2034, 4068,
];

const DMC_RATE_TABLE: [u16; 16] = [
    428, 380, 340, 320, 286, 254, 226, 214, 190, 160, 142, 128, 106, 85, 72, 54,
];

const LENGTH_TABLE: [u8; 32] = [
    10, 254, 20, 2, 40, 4, 80, 6, 160, 8, 60, 10, 14, 12, 26, 14, 12, 16, 24, 18, 48, 20, 96, 22,
    192, 24, 72, 26, 16, 28, 32, 30,
];

#[derive(Clone, Copy)]
struct Envelope {
    start: bool,
    loop_flag: bool,
    constant_volume: bool,
    period: u8,
    divider: u8,
    decay: u8,
}

impl Envelope {
    fn new() -> Self {
        Self {
            start: false,
            loop_flag: false,
            constant_volume: false,
            period: 0,
            divider: 0,
            decay: 0,
        }
    }

    fn clock(&mut self) {
        if self.start {
            self.start = false;
            self.decay = 15;
            self.divider = self.period;
            return;
        }

        if self.divider == 0 {
            self.divider = self.period;
            if self.decay == 0 {
                if self.loop_flag {
                    self.decay = 15;
                }
            } else {
                self.decay -= 1;
            }
        } else {
            self.divider -= 1;
        }
    }

    fn volume(&self) -> u8 {
        if self.constant_volume {
            self.period
        } else {
            self.decay
        }
    }
}

#[derive(Clone, Copy)]
struct Sweep {
    enabled: bool,
    period: u8,
    negate: bool,
    shift: u8,
    reload: bool,
    divider: u8,
}

impl Sweep {
    fn new() -> Self {
        Self {
            enabled: false,
            period: 0,
            negate: false,
            shift: 0,
            reload: false,
            divider: 0,
        }
    }
}

#[derive(Clone, Copy)]
struct Pulse {
    enabled: bool,
    duty: u8,
    timer_reload: u16,
    timer: u16,
    step: u8,
    length_counter: u8,
    length_halt: bool,
    envelope: Envelope,
    sweep: Sweep,
    is_ch1: bool,
}

impl Pulse {
    fn new(is_ch1: bool) -> Self {
        Self {
            enabled: false,
            duty: 0,
            timer_reload: 0,
            timer: 0,
            step: 0,
            length_counter: 0,
            length_halt: false,
            envelope: Envelope::new(),
            sweep: Sweep::new(),
            is_ch1,
        }
    }

    fn clock_timer(&mut self) {
        if self.timer == 0 {
            self.timer = self.timer_reload;
            self.step = (self.step + 1) & 7;
        } else {
            self.timer -= 1;
        }
    }

    fn target_period(&self) -> u16 {
        let change = self.timer_reload >> self.sweep.shift;
        if self.sweep.negate {
            self.timer_reload
                .wrapping_sub(change)
                .wrapping_sub(self.is_ch1 as u16)
        } else {
            self.timer_reload.wrapping_add(change)
        }
    }

    fn sweep_muted(&self) -> bool {
        self.timer_reload < 8 || (!self.sweep.negate && self.target_period() > 0x07FF)
    }

    fn clock_sweep(&mut self) {
        let should_adjust = self.sweep.divider == 0
            && self.sweep.enabled
            && self.sweep.shift != 0
            && !self.sweep_muted();

        if self.sweep.divider == 0 || self.sweep.reload {
            self.sweep.divider = self.sweep.period;
            self.sweep.reload = false;
        } else {
            self.sweep.divider -= 1;
        }

        if should_adjust {
            self.timer_reload = self.target_period();
        }
    }

    fn clock_length(&mut self) {
        if !self.length_halt && self.length_counter > 0 {
            self.length_counter -= 1;
        }
    }

    fn digital_level(&self) -> u8 {
        if !self.enabled || self.length_counter == 0 || self.sweep_muted() {
            return 0;
        }
        if DUTY_TABLE[self.duty as usize][self.step as usize] == 0 {
            0
        } else {
            self.envelope.volume()
        }
    }
}

#[derive(Clone, Copy)]
struct Triangle {
    enabled: bool,
    timer_reload: u16,
    timer: u16,
    step: u8,
    linear_counter: u8,
    linear_reload: u8,
    linear_reload_flag: bool,
    control_flag: bool,
    length_counter: u8,
}

impl Triangle {
    fn new() -> Self {
        Self {
            enabled: false,
            timer_reload: 0,
            timer: 0,
            step: 0,
            linear_counter: 0,
            linear_reload: 0,
            linear_reload_flag: false,
            control_flag: false,
            length_counter: 0,
        }
    }

    fn clock_timer(&mut self) {
        if self.timer == 0 {
            self.timer = self.timer_reload;
            if self.linear_counter > 0 && self.length_counter > 0 && self.timer_reload > 1 {
                self.step = (self.step + 1) & 31;
            }
        } else {
            self.timer -= 1;
        }
    }

    fn clock_quarter_frame(&mut self) {
        if self.linear_reload_flag {
            self.linear_counter = self.linear_reload;
        } else if self.linear_counter > 0 {
            self.linear_counter -= 1;
        }
        if !self.control_flag {
            self.linear_reload_flag = false;
        }
    }

    fn clock_length(&mut self) {
        if !self.control_flag && self.length_counter > 0 {
            self.length_counter -= 1;
        }
    }

    fn digital_level(&self) -> u8 {
        if !self.enabled || self.length_counter == 0 || self.linear_counter == 0 {
            return 0;
        }
        TRI_TABLE[self.step as usize]
    }
}

#[derive(Clone, Copy)]
struct Noise {
    enabled: bool,
    mode: bool,
    timer_reload: u16,
    timer: u16,
    shift_reg: u16,
    length_counter: u8,
    length_halt: bool,
    envelope: Envelope,
}

impl Noise {
    fn new() -> Self {
        Self {
            enabled: false,
            mode: false,
            timer_reload: NOISE_PERIOD_TABLE[0],
            timer: 0,
            shift_reg: 1,
            length_counter: 0,
            length_halt: false,
            envelope: Envelope::new(),
        }
    }

    fn clock_timer(&mut self) {
        if self.timer == 0 {
            self.timer = self.timer_reload;
            let tap = if self.mode { 6 } else { 1 };
            let feedback = (self.shift_reg & 1) ^ ((self.shift_reg >> tap) & 1);
            self.shift_reg >>= 1;
            self.shift_reg |= feedback << 14;
        } else {
            self.timer -= 1;
        }
    }

    fn clock_length(&mut self) {
        if !self.length_halt && self.length_counter > 0 {
            self.length_counter -= 1;
        }
    }

    fn digital_level(&self) -> u8 {
        if !self.enabled || self.length_counter == 0 || (self.shift_reg & 1) != 0 {
            0
        } else {
            self.envelope.volume()
        }
    }
}

#[derive(Clone, Copy)]
struct Dmc {
    enabled: bool,
    irq_enabled: bool,
    loop_flag: bool,
    irq_pending: bool,
    rate_reload: u16,
    timer: u16,
    output_level: u8,

    sample_addr: u16,
    sample_len: u16,
    current_addr: u16,
    bytes_remaining: u16,

    shift_reg: u8,
    bits_remaining: u8,
    sample_buffer: Option<u8>,
    silence: bool,
}

impl Dmc {
    fn new() -> Self {
        Self {
            enabled: false,
            irq_enabled: false,
            loop_flag: false,
            irq_pending: false,
            rate_reload: DMC_RATE_TABLE[0],
            timer: DMC_RATE_TABLE[0],
            output_level: 0,
            sample_addr: 0xC000,
            sample_len: 1,
            current_addr: 0xC000,
            bytes_remaining: 0,
            shift_reg: 0,
            bits_remaining: 8,
            sample_buffer: None,
            silence: true,
        }
    }

    fn restart_sample(&mut self) {
        self.current_addr = self.sample_addr;
        self.bytes_remaining = self.sample_len;
    }

    fn request_addr(&mut self) -> Option<u16> {
        if self.sample_buffer.is_none() && self.bytes_remaining > 0 {
            let addr = self.current_addr;
            self.current_addr = self.current_addr.wrapping_add(1);
            if self.current_addr < 0x8000 {
                self.current_addr = 0x8000;
            }
            self.bytes_remaining -= 1;
            if self.bytes_remaining == 0 {
                if self.loop_flag {
                    self.restart_sample();
                } else if self.irq_enabled {
                    self.irq_pending = true;
                }
            }
            Some(addr)
        } else {
            None
        }
    }

    fn supply_sample(&mut self, data: u8) {
        self.sample_buffer = Some(data);
    }

    fn clock(&mut self) {
        if self.timer == 0 {
            self.timer = self.rate_reload;

            if !self.silence {
                if self.shift_reg & 1 != 0 {
                    if self.output_level <= 125 {
                        self.output_level += 2;
                    }
                } else if self.output_level >= 2 {
                    self.output_level -= 2;
                }
            }

            self.shift_reg >>= 1;
            if self.bits_remaining > 0 {
                self.bits_remaining -= 1;
            }

            if self.bits_remaining == 0 {
                self.bits_remaining = 8;
                if let Some(next) = self.sample_buffer.take() {
                    self.shift_reg = next;
                    self.silence = false;
                } else {
                    self.silence = true;
                }
            }
        } else {
            self.timer -= 1;
        }
    }
}

#[derive(Clone, Debug)]
pub struct ApuChannelDiag {
    pub name: &'static str,
    pub enabled: bool,
    pub length_counter: u8,
    pub timer_reload: u16,
    pub volume: u8,
    pub digital_level: u8,
    pub mute_reason: &'static str,
}

#[derive(Clone, Debug)]
pub struct ApuDiag {
    pub channels: [ApuChannelDiag; 5],
}

pub struct Apu {
    pulse1: Pulse,
    pulse2: Pulse,
    triangle: Triangle,
    noise: Noise,
    dmc: Dmc,
    sample_accum: u32,
    frame_counter_accum: u32,
    frame_mode_5step: bool,
    frame_irq_inhibit: bool,
    frame_irq_pending: bool,
    samples: Vec<f32>,
    /// Pulse/Noise タイマーは CPU の半分のレート（APU レート）で駆動する
    apu_cycle_toggle: bool,
}

impl Apu {
    pub fn new() -> Self {
        Self {
            pulse1: Pulse::new(true),
            pulse2: Pulse::new(false),
            triangle: Triangle::new(),
            noise: Noise::new(),
            dmc: Dmc::new(),
            sample_accum: 0,
            frame_counter_accum: 0,
            frame_mode_5step: false,
            frame_irq_inhibit: false,
            frame_irq_pending: false,
            samples: Vec::with_capacity(2048),
            apu_cycle_toggle: false,
        }
    }

    pub fn write(&mut self, addr: u16, value: u8) {
        match addr {
            0x4000 => {
                self.pulse1.duty = (value >> 6) & 0x03;
                self.pulse1.length_halt = value & 0x20 != 0;
                self.pulse1.envelope.loop_flag = value & 0x20 != 0;
                self.pulse1.envelope.constant_volume = value & 0x10 != 0;
                self.pulse1.envelope.period = value & 0x0F;
            }
            0x4001 => {
                self.pulse1.sweep.enabled = value & 0x80 != 0;
                self.pulse1.sweep.period = (value >> 4) & 0x07;
                self.pulse1.sweep.negate = value & 0x08 != 0;
                self.pulse1.sweep.shift = value & 0x07;
                self.pulse1.sweep.reload = true;
            }
            0x4002 => {
                self.pulse1.timer_reload = (self.pulse1.timer_reload & 0xFF00) | value as u16;
            }
            0x4003 => {
                self.pulse1.timer_reload =
                    (self.pulse1.timer_reload & 0x00FF) | (((value & 0x07) as u16) << 8);
                if self.pulse1.enabled {
                    self.pulse1.length_counter = LENGTH_TABLE[(value >> 3) as usize];
                }
                self.pulse1.step = 0;
                self.pulse1.envelope.start = true;
            }
            0x4004 => {
                self.pulse2.duty = (value >> 6) & 0x03;
                self.pulse2.length_halt = value & 0x20 != 0;
                self.pulse2.envelope.loop_flag = value & 0x20 != 0;
                self.pulse2.envelope.constant_volume = value & 0x10 != 0;
                self.pulse2.envelope.period = value & 0x0F;
            }
            0x4005 => {
                self.pulse2.sweep.enabled = value & 0x80 != 0;
                self.pulse2.sweep.period = (value >> 4) & 0x07;
                self.pulse2.sweep.negate = value & 0x08 != 0;
                self.pulse2.sweep.shift = value & 0x07;
                self.pulse2.sweep.reload = true;
            }
            0x4006 => {
                self.pulse2.timer_reload = (self.pulse2.timer_reload & 0xFF00) | value as u16;
            }
            0x4007 => {
                self.pulse2.timer_reload =
                    (self.pulse2.timer_reload & 0x00FF) | (((value & 0x07) as u16) << 8);
                if self.pulse2.enabled {
                    self.pulse2.length_counter = LENGTH_TABLE[(value >> 3) as usize];
                }
                self.pulse2.step = 0;
                self.pulse2.envelope.start = true;
            }
            0x4008 => {
                self.triangle.control_flag = value & 0x80 != 0;
                self.triangle.linear_reload = value & 0x7F;
            }
            0x400A => {
                self.triangle.timer_reload = (self.triangle.timer_reload & 0xFF00) | value as u16;
            }
            0x400B => {
                self.triangle.timer_reload =
                    (self.triangle.timer_reload & 0x00FF) | (((value & 0x07) as u16) << 8);
                if self.triangle.enabled {
                    self.triangle.length_counter = LENGTH_TABLE[(value >> 3) as usize];
                }
                self.triangle.linear_reload_flag = true;
            }
            0x400C => {
                self.noise.length_halt = value & 0x20 != 0;
                self.noise.envelope.loop_flag = value & 0x20 != 0;
                self.noise.envelope.constant_volume = value & 0x10 != 0;
                self.noise.envelope.period = value & 0x0F;
            }
            0x400E => {
                self.noise.mode = value & 0x80 != 0;
                self.noise.timer_reload = NOISE_PERIOD_TABLE[(value & 0x0F) as usize];
            }
            0x400F => {
                if self.noise.enabled {
                    self.noise.length_counter = LENGTH_TABLE[(value >> 3) as usize];
                }
                self.noise.envelope.start = true;
            }
            0x4010 => {
                self.dmc.irq_enabled = value & 0x80 != 0;
                self.dmc.loop_flag = value & 0x40 != 0;
                self.dmc.rate_reload = DMC_RATE_TABLE[(value & 0x0F) as usize];
                if !self.dmc.irq_enabled {
                    self.dmc.irq_pending = false;
                }
            }
            0x4011 => {
                self.dmc.output_level = value & 0x7F;
            }
            0x4012 => {
                self.dmc.sample_addr = 0xC000 | ((value as u16) << 6);
            }
            0x4013 => {
                self.dmc.sample_len = ((value as u16) << 4) | 1;
            }
            0x4015 => {
                self.pulse1.enabled = value & 0x01 != 0;
                self.pulse2.enabled = value & 0x02 != 0;
                self.triangle.enabled = value & 0x04 != 0;
                self.noise.enabled = value & 0x08 != 0;

                if !self.pulse1.enabled {
                    self.pulse1.length_counter = 0;
                }
                if !self.pulse2.enabled {
                    self.pulse2.length_counter = 0;
                }
                if !self.triangle.enabled {
                    self.triangle.length_counter = 0;
                }
                if !self.noise.enabled {
                    self.noise.length_counter = 0;
                }

                self.dmc.enabled = value & 0x10 != 0;
                if self.dmc.enabled {
                    if self.dmc.bytes_remaining == 0 {
                        self.dmc.restart_sample();
                    }
                } else {
                    self.dmc.bytes_remaining = 0;
                }
                self.dmc.irq_pending = false;
            }
            0x4017 => {
                self.frame_mode_5step = value & 0x80 != 0;
                self.frame_irq_inhibit = value & 0x40 != 0;
                if self.frame_irq_inhibit {
                    self.frame_irq_pending = false;
                }
                self.frame_counter_accum = 0;
                if self.frame_mode_5step {
                    self.clock_quarter_frame();
                    self.clock_half_frame();
                }
            }
            _ => {}
        }
    }

    pub fn read_status(&mut self) -> u8 {
        let status = ((self.pulse1.length_counter > 0) as u8)
            | (((self.pulse2.length_counter > 0) as u8) << 1)
            | (((self.triangle.length_counter > 0) as u8) << 2)
            | (((self.noise.length_counter > 0) as u8) << 3)
            | (((self.dmc.bytes_remaining > 0) as u8) << 4)
            | ((self.frame_irq_pending as u8) << 6)
            | ((self.dmc.irq_pending as u8) << 7);
        self.frame_irq_pending = false;
        status
    }

    pub fn step(&mut self, cpu_cycles: usize) {
        for _ in 0..cpu_cycles {
            self.clock_frame_counter();

            // Triangle と DMC は CPU レート（毎サイクル）
            self.triangle.clock_timer();
            self.dmc.clock();

            // Pulse と Noise は APU レート（CPU の半分 = 2 CPU サイクルに 1 回）
            self.apu_cycle_toggle = !self.apu_cycle_toggle;
            if self.apu_cycle_toggle {
                self.pulse1.clock_timer();
                self.pulse2.clock_timer();
                self.noise.clock_timer();
            }

            self.sample_accum += SAMPLE_RATE;
            if self.sample_accum >= CPU_HZ {
                self.sample_accum -= CPU_HZ;
                self.samples.push(Self::nes_mix(
                    self.pulse1.digital_level(),
                    self.pulse2.digital_level(),
                    self.triangle.digital_level(),
                    self.noise.digital_level(),
                    self.dmc.output_level,
                ));
                if self.samples.len() > 8192 {
                    self.samples.drain(0..2048);
                }
            }
        }
    }

    pub fn take_samples(&mut self) -> Vec<f32> {
        std::mem::take(&mut self.samples)
    }

    pub fn poll_irq(&mut self) -> bool {
        let frame = self.frame_irq_pending;
        let dmc_irq = self.dmc.irq_pending;
        if frame {
            self.frame_irq_pending = false;
        }
        if dmc_irq {
            self.dmc.irq_pending = false;
        }
        frame || dmc_irq
    }

    pub fn dmc_request_addr(&mut self) -> Option<u16> {
        self.dmc.request_addr()
    }

    pub fn dmc_supply_sample(&mut self, data: u8) {
        self.dmc.supply_sample(data);
    }

    fn clock_frame_counter(&mut self) {
        self.frame_counter_accum = self.frame_counter_accum.wrapping_add(1);

        if !self.frame_mode_5step {
            match self.frame_counter_accum {
                7457 | 22371 => self.clock_quarter_frame(),
                14913 => {
                    self.clock_quarter_frame();
                    self.clock_half_frame();
                }
                29829 => {
                    self.clock_quarter_frame();
                    self.clock_half_frame();
                    if !self.frame_irq_inhibit {
                        self.frame_irq_pending = true;
                    }
                }
                29830 => self.frame_counter_accum = 0,
                _ => {}
            }
        } else {
            match self.frame_counter_accum {
                7457 | 22371 => self.clock_quarter_frame(),
                14913 | 37281 => {
                    self.clock_quarter_frame();
                    self.clock_half_frame();
                }
                37282 => self.frame_counter_accum = 0,
                _ => {}
            }
        }
    }

    fn clock_quarter_frame(&mut self) {
        self.pulse1.envelope.clock();
        self.pulse2.envelope.clock();
        self.noise.envelope.clock();
        self.triangle.clock_quarter_frame();
    }

    fn clock_half_frame(&mut self) {
        self.pulse1.clock_length();
        self.pulse2.clock_length();
        self.noise.clock_length();
        self.triangle.clock_length();
        self.pulse1.clock_sweep();
        self.pulse2.clock_sweep();
    }

    pub fn diagnose(&self) -> ApuDiag {
        let pulse_diag = |name: &'static str, p: &Pulse| {
            let mute = if !p.enabled {
                "disabled"
            } else if p.length_counter == 0 {
                "length=0"
            } else if p.sweep_muted() {
                if p.timer_reload < 8 {
                    "period<8"
                } else {
                    "target>7FF"
                }
            } else {
                ""
            };
            ApuChannelDiag {
                name,
                enabled: p.enabled,
                length_counter: p.length_counter,
                timer_reload: p.timer_reload,
                volume: p.envelope.volume(),
                digital_level: p.digital_level(),
                mute_reason: mute,
            }
        };
        let tri = &self.triangle;
        let tri_mute = if !tri.enabled {
            "disabled"
        } else if tri.length_counter == 0 {
            "length=0"
        } else if tri.linear_counter == 0 {
            "linear=0"
        } else {
            ""
        };
        let noi = &self.noise;
        let noi_mute = if !noi.enabled {
            "disabled"
        } else if noi.length_counter == 0 {
            "length=0"
        } else if (noi.shift_reg & 1) != 0 {
            ""
        } else {
            ""
        };
        ApuDiag {
            channels: [
                pulse_diag("P1", &self.pulse1),
                pulse_diag("P2", &self.pulse2),
                ApuChannelDiag {
                    name: "Tri",
                    enabled: tri.enabled,
                    length_counter: tri.length_counter,
                    timer_reload: tri.timer_reload,
                    volume: tri.digital_level(),
                    digital_level: tri.digital_level(),
                    mute_reason: tri_mute,
                },
                ApuChannelDiag {
                    name: "Noi",
                    enabled: noi.enabled,
                    length_counter: noi.length_counter,
                    timer_reload: noi.timer_reload,
                    volume: noi.envelope.volume(),
                    digital_level: noi.digital_level(),
                    mute_reason: noi_mute,
                },
                ApuChannelDiag {
                    name: "DMC",
                    enabled: self.dmc.enabled,
                    length_counter: 0,
                    timer_reload: self.dmc.rate_reload,
                    volume: self.dmc.output_level,
                    digital_level: self.dmc.output_level,
                    mute_reason: if !self.dmc.enabled { "disabled" } else { "" },
                },
            ],
        }
    }

    /// NESdev APU Mixer の非線形式。
    fn nes_mix(p1: u8, p2: u8, tri: u8, noise: u8, dmc: u8) -> f32 {
        let pulse_sum = p1 as f32 + p2 as f32;
        let pulse_out = if pulse_sum <= 0.0 {
            0.0
        } else {
            95.52 / (8128.0 / pulse_sum + 100.0)
        };

        let tnd_in = tri as f32 / 8227.0 + noise as f32 / 12241.0 + dmc as f32 / 22638.0;
        let tnd_out = if tnd_in <= 0.0 {
            0.0
        } else {
            159.79 / (1.0 / tnd_in + 100.0)
        };

        (pulse_out + tnd_out) * 0.65
    }
}
