//! 最小 APU: Pulse 1 チャンネルのみ（デューティ・周期・音量）。教材用。
//!
//! NES の APU は Pulse 1/2・三角波・ノイズ・DPCM の 5 チャンネルを持つが、
//! mini では Pulse 1 だけを実装している。

/// デューティサイクルテーブル（4 パターン × 8 ステップ）。
/// 1 が「音あり」、0 が「無音」。$4000 の bit6-7 で選択する。
///   0: 12.5%（1/8 デューティ）
///   1: 25%（2/8 デューティ）
///   2: 50%（4/8 デューティ、いわゆる矩形波）
///   3: 75%（6/8 デューティ）
const DUTY_TABLE: [[u8; 8]; 4] = [
    [0, 1, 0, 0, 0, 0, 0, 0], // 12.5%
    [0, 1, 1, 0, 0, 0, 0, 0], // 25%
    [0, 1, 1, 1, 1, 0, 0, 0], // 50%
    [1, 0, 0, 1, 1, 1, 1, 1], // 75%
];

/// NES CPU のクロック周波数（約 1.79 MHz）
const CPU_HZ: u32 = 1_789_773;
/// 出力オーディオのサンプリングレート（44.1 kHz）
const SAMPLE_RATE: u32 = 44_100;

/// 最小 APU（Pulse 1 のみ）。$4000（デューティ・音量）, $4002/$4003（周期）を扱う。
pub struct Apu {
    pulse1_duty: u8,
    pulse1_volume: u8,
    pulse1_period: u16,
    pulse1_timer: u16,
    pulse1_step: u8,
    sample_accum: u32,
    samples: Vec<f32>,
}

impl Apu {
    pub fn new() -> Self {
        Self {
            pulse1_duty: 0,
            pulse1_volume: 0,
            pulse1_period: 0,
            pulse1_timer: 0,
            pulse1_step: 0,
            sample_accum: 0,
            samples: Vec::with_capacity(2048),
        }
    }

    pub fn write(&mut self, addr: u16, value: u8) {
        match addr {
            // $4000: デューティサイクル (bit7-6) と音量 (bit3-0) を設定
            0x4000 => {
                self.pulse1_duty = (value >> 6) & 0x03;
                self.pulse1_volume = value & 0x0F; // 0=無音, 15=最大音量
            }
            // $4002: タイマー周期の下位 8 ビット
            0x4002 => {
                self.pulse1_period = (self.pulse1_period & 0x0700) | value as u16;
            }
            // $4003: タイマー周期の上位 3 ビット + ノート長（上位 5 ビット）
            // 書き込みでデューティシーケンサをリセット（位相リセット）
            0x4003 => {
                self.pulse1_period = (self.pulse1_period & 0x00FF) | ((value as u16 & 0x07) << 8);
                self.pulse1_step = 0; // 波形を先頭から再生し直す
            }
            _ => {}
        }
    }

    pub fn read_status(&self) -> u8 {
        0x01
    }

    /// CPU 1 サイクルごとに 1 回呼ぶ。内部タイマーを進め、出力を更新する。
    ///
    /// Pulse チャンネルの周波数 = CPU_HZ / ((period + 1) × 2 × 8)
    /// 例: period=254 → 約 440 Hz（ラ音）
    pub fn step(&mut self) {
        // タイマーが 0 になったらデューティシーケンサを 1 ステップ進める
        if self.pulse1_timer == 0 {
            let period = (self.pulse1_period + 1) * 2; // タイマーリロード値
            self.pulse1_timer = period;
            self.pulse1_step = (self.pulse1_step + 1) & 7; // 0〜7 の 8 ステップを循環
        } else {
            self.pulse1_timer -= 1;
        }

        // サンプリングレート変換（整数のみで誤差蓄積方式）
        // CPU クロックごとに SAMPLE_RATE を加算し、CPU_HZ を超えたら 1 サンプル出力
        self.sample_accum += SAMPLE_RATE;
        if self.sample_accum >= CPU_HZ {
            self.sample_accum -= CPU_HZ;
            let pulse = self.pulse1_output() as f32 / 15.0; // 0.0〜1.0 に正規化
            self.samples.push(pulse * 0.35); // Web 再生向けにやや大きめ（クリップしにくい矩形波）
            // サンプルが溜まりすぎたら古い方を捨てる（遅延防止）
            if self.samples.len() > 8192 {
                self.samples.drain(0..2048);
            }
        }
    }

    /// 現在の Pulse 1 出力（0..=15）。サンプルレート変換時に使う。
    pub fn pulse1_output(&self) -> u8 {
        if DUTY_TABLE[self.pulse1_duty as usize][self.pulse1_step as usize] != 0 {
            self.pulse1_volume
        } else {
            0
        }
    }

    pub fn take_samples(&mut self) -> Vec<f32> {
        std::mem::take(&mut self.samples)
    }
}
