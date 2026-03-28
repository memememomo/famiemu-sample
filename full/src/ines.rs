#[derive(Debug, Clone, Copy)]
pub enum Mirroring {
    Horizontal,
    Vertical,
}

#[derive(Debug, Clone)]
pub struct Rom {
    pub prg_rom: Vec<u8>,
    pub chr_rom: Vec<u8>,
    pub chr_is_ram: bool,
    pub mapper: u8,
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

        let prg_banks = bytes[4] as usize;
        let chr_banks = bytes[5] as usize;
        let flags6 = bytes[6];
        let flags7 = bytes[7];

        let mapper = (flags6 >> 4) | (flags7 & 0xF0);
        let has_trainer = flags6 & 0x04 != 0;
        let mirroring = if flags6 & 0x01 != 0 {
            Mirroring::Vertical
        } else {
            Mirroring::Horizontal
        };

        if mapper != 0 && mapper != 1 && mapper != 2 && mapper != 3 && mapper != 4 {
            return Err(format!(
                "Unsupported mapper: {mapper}. Supported mappers: 0 (NROM), 1 (MMC1), 2 (UxROM), 3 (CNROM), 4 (MMC3)."
            ));
        }

        let mut cursor = 16usize;
        if has_trainer {
            cursor += 512;
        }

        let prg_size = prg_banks * 16 * 1024;
        let chr_size = chr_banks * 8 * 1024;

        if bytes.len() < cursor + prg_size + chr_size {
            return Err("ROM data is truncated".to_string());
        }

        let prg_rom = bytes[cursor..cursor + prg_size].to_vec();
        cursor += prg_size;

        // If CHR ROM is absent, allocate CHR RAM (8 KB).
        let chr_is_ram = chr_size == 0;
        let chr_rom = if chr_is_ram {
            vec![0; 8 * 1024]
        } else {
            bytes[cursor..cursor + chr_size].to_vec()
        };

        Ok(Self {
            prg_rom,
            chr_rom,
            chr_is_ram,
            mapper,
            mirroring,
        })
    }
}
