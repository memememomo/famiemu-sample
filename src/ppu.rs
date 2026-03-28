//! ステップ05: PPU の最小実装（背景 + スプライト 8x8、1 スキャンラインあたり最大 8 体）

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

pub struct Ppu {
    chr: Vec<u8>,        // キャラクターデータ（パターンテーブル）。ROM か RAM かはフラグで判断
    chr_is_ram: bool,    // true なら CHR RAM（書き込み可）、false なら CHR ROM（読み取り専用）
    vram: [u8; 0x800],   // ネームテーブル用 VRAM（2KB。ミラーリングで実質 2 面分）
    palette_ram: [u8; 32], // パレット RAM（背景 16 色 + スプライト 16 色）
    oam: [u8; 256],      // スプライト属性メモリ（64 スプライト × 4 バイト）
    oam_addr: u8,        // $2003 で指定する OAM アドレス（$2004 の読み書きに使う）
    // ── CPU から見える PPU レジスタ ──────────────────────────────────
    ctrl: u8,   // $2000 PPUCTRL: NMI 許可・パターンテーブル選択・ネームテーブル選択など
    mask: u8,   // $2001 PPUMASK: 背景・スプライト表示の有効化フラグ
    status: u8, // $2002 PPUSTATUS: VBlank 中かどうかなどを CPU に伝えるフラグ
    // ── VRAM アドレス（Loopy 方式を簡略化） ─────────────────────────
    vram_addr: u16,    // 現在の VRAM アドレス（$2006 × 2 回書き込みで設定）
    temp_addr: u16,    // 一時アドレス（スクロール計算の中間値）
    fine_x: u8,        // ピクセル単位の水平スクロールオフセット（0〜7）
    write_toggle: bool, // $2005/$2006 への 2 回書き込みのどちら側かを示すフラグ
    read_buffer: u8,   // $2007 読み取り時の 1 サイクル遅延バッファ
    // ── タイミング ───────────────────────────────────────────────────
    cycle: usize,      // 現在のスキャンライン内サイクル（0〜340）
    scanline: isize,   // 現在のスキャンライン（0〜261。261 はプリレンダー行）
    mirroring: Mirroring,
    pub frame_ready: bool,   // 1 フレーム分の描画が完了したことを Bus/Emulator に伝えるフラグ
    pub nmi_pending: bool,   // VBlank 開始時に立てる NMI 要求フラグ
    framebuffer: Vec<u8>,    // RGBA 形式の 256×240 ピクセルバッファ
}

impl Ppu {
    pub fn new(chr: Vec<u8>, chr_is_ram: bool, mirroring: Mirroring) -> Self {
        Self {
            chr,
            chr_is_ram,
            vram: [0; 0x800],
            palette_ram: [0; 32],
            oam: [0; 256],
            oam_addr: 0,
            ctrl: 0,
            mask: 0,
            status: 0,
            vram_addr: 0,
            temp_addr: 0,
            fine_x: 0,
            write_toggle: false,
            read_buffer: 0,
            cycle: 0,
            scanline: 0,
            mirroring,
            frame_ready: false,
            nmi_pending: false,
            framebuffer: vec![0; WIDTH * HEIGHT * 4],
        }
    }

    pub fn oam_dma_write(&mut self, page: &[u8; 256]) {
        for (i, &b) in page.iter().enumerate() {
            self.oam[i] = b;
        }
    }

    pub fn framebuffer(&self) -> &[u8] {
        &self.framebuffer
    }

    pub fn take_nmi(&mut self) -> bool {
        let v = self.nmi_pending;
        self.nmi_pending = false;
        v
    }

    fn chr_read(&self, addr: u16) -> u8 {
        let i = (addr as usize) & 0x1FFF;
        self.chr.get(i).copied().unwrap_or(0)
    }

    /// ネームテーブルアドレスをミラーリング方式に応じて 2KB VRAM 内のインデックスに変換する。
    ///
    /// NES には 4 つのネームテーブル領域（NT0〜NT3）があるが、VRAM は 2KB しかないため
    /// カートリッジ基板のピン接続によって 2 種類のミラーリングが生まれる:
    ///   - 水平ミラー: NT0=NT1（上下が同じ）→ 横スクロール向き
    ///   - 垂直ミラー: NT0=NT2（左右が同じ）→ 縦スクロール向き
    fn mirror_vram_addr(&self, addr: u16) -> usize {
        let base = (addr as usize - 0x2000) & 0x0FFF; // $2000 起点に正規化
        let table = base / 0x400;  // どのネームテーブル（0〜3）か
        let offset = base & 0x3FF; // テーブル内オフセット
        match (self.mirroring, table) {
            (Mirroring::Vertical, 0 | 2) => offset,          // NT0, NT2 → VRAM 前半
            (Mirroring::Vertical, 1 | 3) => 0x400 + offset,  // NT1, NT3 → VRAM 後半
            (Mirroring::Horizontal, 0 | 1) => offset,         // NT0, NT1 → VRAM 前半
            (Mirroring::Horizontal, 2 | 3) => 0x400 + offset, // NT2, NT3 → VRAM 後半
            _ => offset,
        }
    }

    /// パレット RAM アドレスを 0〜31 のインデックスに変換する。
    /// $3F10/$3F14/$3F18/$3F1C は背景色の透明色ミラーとして $3F00〜$3F0C に対応する。
    fn mirror_palette_addr(addr: u16) -> usize {
        let mut idx = (addr as usize - 0x3F00) & 0x1F;
        if matches!(idx, 0x10 | 0x14 | 0x18 | 0x1C) {
            idx -= 0x10; // スプライト透明色は背景透明色と同じ扱い
        }
        idx
    }

    fn ppu_read(&self, addr: u16) -> u8 {
        let addr = addr & 0x3FFF;
        match addr {
            0x0000..=0x1FFF => self.chr_read(addr),
            0x2000..=0x3EFF => self.vram[self.mirror_vram_addr(addr)],
            0x3F00..=0x3FFF => self.palette_ram[Self::mirror_palette_addr(addr)],
            _ => 0,
        }
    }

    fn ppu_write(&mut self, addr: u16, value: u8) {
        let addr = addr & 0x3FFF;
        match addr {
            0x0000..=0x1FFF => {
                if self.chr_is_ram {
                    let i = (addr as usize) & 0x1FFF;
                    if i < self.chr.len() {
                        self.chr[i] = value;
                    }
                }
            }
            0x2000..=0x3EFF => self.vram[self.mirror_vram_addr(addr)] = value,
            0x3F00..=0x3FFF => {
                let idx = Self::mirror_palette_addr(addr);
                self.palette_ram[idx] = value & 0x3F;
            }
            _ => {}
        }
    }

    fn increment_vram_addr(&mut self) {
        let inc = if self.ctrl & 0x04 != 0 { 32 } else { 1 };
        self.vram_addr = self.vram_addr.wrapping_add(inc) & 0x3FFF;
    }

    pub fn cpu_read(&mut self, addr: u16) -> u8 {
        match addr & 7 {
            // $2002 PPUSTATUS: VBlank フラグなどを読む。読むと VBlank フラグがクリアされる
            2 => {
                let status = self.status;
                self.status &= 0x7F;       // VBlank フラグ (bit7) をクリア
                self.write_toggle = false;  // 書き込みトグルもリセット
                status
            }
            // $2003 OAMADDR の現在値を返す（ほぼ使われない）
            3 => self.oam_addr,
            // $2004 OAMDATA: OAM の現在アドレスのデータを読む
            4 => self.oam[self.oam_addr as usize],
            // $2007 PPUDATA: VRAM からデータを読む（パレット以外は 1 サイクル遅延バッファ経由）
            7 => {
                let a = self.vram_addr;
                self.increment_vram_addr();
                if a <= 0x3EFF {
                    // パターン/ネームテーブル領域: バッファから返して次を先読み
                    let result = self.read_buffer;
                    self.read_buffer = self.ppu_read(a);
                    result
                } else {
                    // パレット領域: 遅延なしで即時返却（バッファにはミラー先を入れる）
                    let result = self.ppu_read(a);
                    self.read_buffer = self.ppu_read(a.wrapping_sub(0x1000));
                    result
                }
            }
            _ => 0,
        }
    }

    pub fn cpu_write(&mut self, addr: u16, value: u8) {
        match addr & 7 {
            // $2000 PPUCTRL: 各種制御フラグ。bit0-1 がネームテーブル番号で temp_addr に反映
            0 => {
                self.ctrl = value;
                // ネームテーブル選択ビットを temp_addr の bit10-11 に書き込む
                self.temp_addr = (self.temp_addr & !0x0C00) | (((value as u16) & 0x03) << 10);
            }
            // $2001 PPUMASK: 背景・スプライト表示の有効/無効などを設定
            1 => self.mask = value,
            // $2003 OAMADDR: 次の $2004 アクセスの OAM アドレスを設定
            3 => self.oam_addr = value,
            // $2004 OAMDATA: OAM に 1 バイト書き込み、アドレスを +1
            4 => {
                self.oam[self.oam_addr as usize] = value;
                self.oam_addr = self.oam_addr.wrapping_add(1);
            }
            // $2005 PPUSCROLL: 2 回書き込みで temp_addr（と fine_x）のみ更新。vram_addr には
            // 直接触れない（実機はプリレンダの dot 257 などで t→v コピー）。famiemu 本実装と同じ。
            // mini は BG 描画でスクロールを使わないが、誤った vram_addr 更新は $2007 等の挙動を壊す。
            5 => {
                if !self.write_toggle {
                    // 1 回目: 水平スクロール（fine_x と temp_addr の coarse_x）
                    self.fine_x = value & 0x07;
                    self.temp_addr = (self.temp_addr & !0x001F) | ((value as u16 >> 3) & 0x001F);
                } else {
                    // 2 回目: 垂直スクロール（temp_addr の coarse_y と fine_y）
                    self.temp_addr = (self.temp_addr & !0x73E0)
                        | (((value as u16 >> 3) & 0x001F) << 5)
                        | (((value as u16) & 0x0007) << 12);
                }
                self.write_toggle = !self.write_toggle;
            }
            // $2006 PPUADDR: 2 回書き込みで VRAM アドレスを設定（上位バイト → 下位バイト）
            6 => {
                if !self.write_toggle {
                    // 1 回目: 上位 6 ビット（bit14 はクリア）
                    self.temp_addr = (self.temp_addr & 0x00FF) | (((value as u16) & 0x3F) << 8);
                } else {
                    // 2 回目: 下位 8 ビット。完成した temp_addr を vram_addr に反映
                    self.temp_addr = (self.temp_addr & 0x7F00) | value as u16;
                    self.vram_addr = self.temp_addr;
                }
                self.write_toggle = !self.write_toggle;
            }
            // $2007 PPUDATA: vram_addr に 1 バイト書き込み、アドレスを自動インクリメント
            7 => {
                self.ppu_write(self.vram_addr, value);
                self.increment_vram_addr();
            }
            _ => {}
        }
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

    fn render_background(&mut self) {
        let show_bg = self.mask & 0x08 != 0; // PPUMASK bit3: 背景表示有効フラグ
        if !show_bg {
            self.clear_frame();
            return;
        }

        // mini はスクロール未実装。$2006 の書き込み先アドレスをスクロールとして扱うと、
        // nametable 更新用のアドレス設定で画面がずれてしまうため固定表示にする。
        let base_nt = (self.ctrl & 0x03) as usize; // PPUCTRL bit0-1: ベースネームテーブル
        let scroll_x = 0usize;
        let scroll_y = 0usize;
        // PPUCTRL bit4: 背景パターンテーブル選択（0=$0000, 1=$1000）
        let pattern_base = if self.ctrl & 0x10 != 0 { 0x1000usize } else { 0x0000usize };

        for y in 0..HEIGHT {
            for x in 0..WIDTH {
                let world_x = x + scroll_x;
                let world_y = y + scroll_y;

                // どのネームテーブルを参照するか（スクロールで画面をまたぐ場合に変わる）
                let nt_x = (world_x / 256) & 1;
                let nt_y = (world_y / 240) & 1;

                // タイル座標（8 ピクセル単位）とタイル内ピクセル座標
                let coarse_x = (world_x % 256) / 8;
                let coarse_y = (world_y % 240) / 8;
                let fine_x = world_x & 7;
                let fine_y = world_y & 7;

                // ネームテーブルからタイル番号を読む
                let nt_index = (base_nt + nt_x + (nt_y * 2)) & 0x03;
                let nt_base = 0x2000 + (nt_index as u16 * 0x400);
                let tile_addr = nt_base + (coarse_y as u16 * 32) + coarse_x as u16;
                let tile = self.ppu_read(tile_addr) as usize;

                // アトリビュートテーブルからパレット番号を読む（2×2 タイルブロック単位）
                let attr_addr =
                    nt_base + 0x03C0 + ((coarse_y / 4) as u16 * 8) + (coarse_x / 4) as u16;
                let attr = self.ppu_read(attr_addr);
                // 4 つのタイルブロックのうちどの 2 ビットを使うかをシフト量で決める
                let shift = ((coarse_y & 0x02) << 1) | (coarse_x & 0x02);
                let palette_select = (attr >> shift) & 0x03;

                // パターンテーブルから 2 ビットプレーンを読み、ピクセルカラーインデックスを合成
                // plane0 = bit0、plane1 = bit1 として (plane1 << 1 | plane0) が 0〜3 のピクセル値
                let tile_base = pattern_base + (tile * 16);
                let plane0 = self.chr_read((tile_base + fine_y) as u16);
                let plane1 = self.chr_read((tile_base + fine_y + 8) as u16);
                let bit = 7 - fine_x; // MSB が左端 (x=0) になるようにビット位置を反転
                let lo = (plane0 >> bit) & 1;
                let hi = (plane1 >> bit) & 1;
                let px = (hi << 1) | lo; // 0=透明, 1〜3=パレットインデックス

                // パレット RAM から実際のパレットインデックス (0〜63) を取得
                let palette_index = if px == 0 {
                    self.palette_ram[0] // 透明色は共通背景色 ($3F00)
                } else {
                    // famiemu 本実装と同じインデックス（palette_select*4+px。+1 は誤り）
                    let pal_addr = (palette_select as usize * 4) + px as usize;
                    self.palette_ram[pal_addr & 0x1F]
                } as usize;

                self.write_rgb(x, y, palette_index & 0x3F);
            }
        }
    }

    /// スプライト描画（8x8 のみ、1 スキャンラインあたり先頭 8 体）。
    /// mini ではスプライト 0 ヒット・オーバーフローは未実装。
    /// OAM の各スプライトは 4 バイト: [Y, タイル番号, 属性, X]
    fn render_sprites(&mut self) {
        // PPUCTRL bit3: スプライトパターンテーブル選択（0=$0000, 1=$1000）
        let sprite_table = if self.ctrl & 0x08 != 0 { 0x1000usize } else { 0x0000usize };

        for scan_y in 0..HEIGHT {
            let scan_y_i = scan_y as i32;

            // このスキャンラインに乗るスプライトを最大 8 体収集
            let mut indices = [0usize; 8];
            let mut n = 0usize;
            for i in 0..64 {
                if n >= 8 { break; } // 1 ラインに 8 体まで（実機仕様）
                // OAM[0]: Y 座標（実際の描画開始は Y+1 行目）
                let sy = self.oam[i * 4] as i32 + 1;
                if scan_y_i >= sy && scan_y_i < sy + 8 {
                    indices[n] = i;
                    n += 1;
                }
            }

            // 後ろのスプライト（インデックス大）を先に描くことで優先度を実現
            for &idx in indices[..n].iter().rev() {
                let sy   = self.oam[idx * 4]     as i32 + 1;
                let tile = self.oam[idx * 4 + 1] as usize;
                let attr = self.oam[idx * 4 + 2]; // bit7=垂直反転, bit6=水平反転, bit1-0=パレット
                let sx   = self.oam[idx * 4 + 3] as i32;

                let flip_v  = attr & 0x80 != 0; // 垂直反転
                let flip_h  = attr & 0x40 != 0; // 水平反転
                let pal_sel = (attr & 0x03) as usize; // スプライトパレット 0〜3

                // タイル内の行インデックス（反転なら上下を入れ替える）
                let row = (scan_y_i - sy) as usize;
                let row = if flip_v { 7 - row } else { row };

                // パターンテーブルから 2 プレーン読み取り
                let tile_base = sprite_table + tile * 16;
                let plane0 = self.chr_read((tile_base + row) as u16);
                let plane1 = self.chr_read((tile_base + row + 8) as u16);

                for col in 0..8 {
                    // 水平反転: flip_h=false なら MSB が左端（col=0）
                    let bit = if flip_h { col } else { 7 - col };
                    let lo = (plane0 >> bit) & 1;
                    let hi = (plane1 >> bit) & 1;
                    let px = (hi << 1) | lo;
                    if px == 0 { continue; } // 透明ピクセルはスキップ

                    // スプライトパレットは $3F10〜$3F1F（背景パレットの後半）
                    let pal_idx = 0x10 + pal_sel * 4 + px as usize;
                    let palette_index = self.palette_ram[pal_idx & 0x1F] as usize;
                    let px_pos = sx + col as i32;
                    if px_pos >= 0 && px_pos < WIDTH as i32 {
                        self.write_rgb(px_pos as usize, scan_y, palette_index & 0x3F);
                    }
                }
            }
        }
    }

    /// PPU を 1 サイクル進める。
    ///
    /// NES の PPU は 1 フレーム = 262 スキャンライン × 341 サイクル。
    ///   - スキャンライン 0〜239: 可視ライン（描画）
    ///   - スキャンライン 240: アイドル
    ///   - スキャンライン 241: VBlank 開始（cycle=1 で NMI 発火・描画を行う）
    ///   - スキャンライン 261: プリレンダーライン（VBlank フラグクリア）
    ///
    /// mini では背景・スプライト描画をまとめてスキャンライン 241 の cycle=1 で行う（簡略化）。
    pub fn step(&mut self) {
        // スキャンライン 241、cycle=1: VBlank 開始。フレームをここで一括描画する。
        if self.scanline == 241 && self.cycle == 1 {
            self.status |= 0x80; // VBlank フラグ (bit7) をセット
            if self.ctrl & 0x80 != 0 {
                self.nmi_pending = true; // PPUCTRL bit7 が 1 なら NMI を要求
            }
            self.render_background();
            if self.mask & 0x10 != 0 { // PPUMASK bit4: スプライト表示有効フラグ
                self.render_sprites();
            }
            self.frame_ready = true; // Emulator ループへ「1 フレーム完成」を通知
        }

        // スキャンライン 261、cycle=1: プリレンダーライン開始。VBlank フラグをクリア。
        if self.scanline == 261 && self.cycle == 1 {
            self.status &= !0xE0; // VBlank・スプライト0ヒット・オーバーフローをクリア
        }

        // サイクルとスキャンラインのカウンタを更新
        self.cycle += 1;
        if self.cycle > 340 { // 1 スキャンラインは 0〜340 の 341 サイクル
            self.cycle = 0;
            self.scanline += 1;
            if self.scanline > 261 { // 0〜261 の 262 スキャンラインで 1 フレーム
                self.scanline = 0;
            }
        }
    }
}
