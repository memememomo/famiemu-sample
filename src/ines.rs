//! ステップ02: iNES ROM の読み込み（Mapper 0 のみ）
//!
//! iNES フォーマットのヘッダ構造（16 バイト）:
//!   [0..4]  マジックバイト "NES\x1A"
//!   [4]     PRG ROM バンク数（16KB 単位）
//!   [5]     CHR ROM バンク数（8KB 単位）。0 なら CHR RAM
//!   [6]     フラグ6: bit0=ミラーリング, bit2=トレーナー有無, bit4-7=マッパー下位 4 ビット
//!   [7]     フラグ7: bit4-7=マッパー上位 4 ビット
//!   [8..16] 現在は未使用（iNES 2.0 拡張フィールド）
//!
//! この実装は Mapper 0（NROM）のみをサポートする。

/// ネームテーブルのミラーリング方式。カートリッジの基板配線で決まる。
#[derive(Debug, Clone, Copy)]
pub enum Mirroring {
    Horizontal, // 上下が同じ内容になる（横スクロール向け）
    Vertical,   // 左右が同じ内容になる（縦スクロール向け）
}

#[derive(Debug, Clone)]
pub struct Rom {
    pub prg_rom: Vec<u8>,
    pub chr_rom: Vec<u8>,
    pub chr_is_ram: bool,
    pub mirroring: Mirroring,
}

impl Rom {
    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() < 16 {
            return Err("ROM is too small".to_string());
        }
        if &bytes[0..4] != b"NES\x1A" {
            return Err("Invalid iNES header".to_string());
        }

        let prg_banks = bytes[4] as usize; // PRG ROM サイズ（× 16KB）
        let chr_banks = bytes[5] as usize; // CHR ROM サイズ（× 8KB）。0 なら CHR RAM
        let flags6 = bytes[6]; // bit0=ミラーリング, bit2=トレーナー, bit4-7=マッパー下位
        let flags7 = bytes[7]; // bit4-7=マッパー上位
        // マッパー番号を上位 4 ビット + 下位 4 ビットで合成
        let mapper = (flags6 >> 4) | (flags7 & 0xF0);

        if mapper != 0 {
            return Err(format!(
                "Unsupported mapper: {}. Mini supports only Mapper 0 (NROM).",
                mapper
            ));
        }

        // flags6 bit0: 0=水平ミラー, 1=垂直ミラー
        let mirroring = if flags6 & 0x01 != 0 {
            Mirroring::Vertical
        } else {
            Mirroring::Horizontal
        };

        // トレーナーが存在する場合は 512 バイトスキップ（ヘッダ直後に配置される）
        let has_trainer = flags6 & 0x04 != 0;
        let mut cursor = 16; // ヘッダは固定 16 バイト
        if has_trainer {
            cursor += 512;
        }

        let prg_size = prg_banks * 16 * 1024;
        let chr_size = chr_banks * 8 * 1024;
        if bytes.len() < cursor + prg_size + chr_size {
            return Err("ROM data truncated".to_string());
        }

        let prg_rom = bytes[cursor..cursor + prg_size].to_vec();
        cursor += prg_size;

        // CHR ROM が 0 バンクの場合は書き込み可能な CHR RAM（8KB）を用意する
        // これは一部のゲームがパターンデータをソフトウェアで生成するため
        let (chr_rom, chr_is_ram) = if chr_size == 0 {
            (vec![0u8; 8 * 1024], true) // CHR RAM として確保
        } else {
            (bytes[cursor..cursor + chr_size].to_vec(), false) // CHR ROM をコピー
        };

        Ok(Self {
            prg_rom,
            chr_rom,
            chr_is_ram,
            mirroring,
        })
    }
}
