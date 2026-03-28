use std::env;
use std::fs;
use std::io::Write;
use std::process;

use famiemu::Emulator;

fn save_ppm(path: &str, width: usize, height: usize, rgba: &[u8]) {
    let mut f = fs::File::create(path).expect("create ppm");
    write!(f, "P6\n{width} {height}\n255\n").unwrap();
    for y in 0..height {
        for x in 0..width {
            let i = (y * width + x) * 4;
            f.write_all(&rgba[i..i + 3]).unwrap();
        }
    }
}

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        eprintln!("Usage: cargo run --bin frame_dump -- <rom.nes> [frames_csv]");
        eprintln!("  frames_csv: comma-separated frame numbers to dump (default: 300,600,900,1200)");
        process::exit(2);
    }

    let rom_path = &args[1];
    let dump_frames: Vec<usize> = args
        .get(2)
        .map(|s| s.split(',').filter_map(|v| v.trim().parse().ok()).collect())
        .unwrap_or_else(|| vec![300, 600, 900, 1200]);

    let max_frame = *dump_frames.iter().max().unwrap_or(&1200);

    let rom = match fs::read(rom_path) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("Failed to read ROM {rom_path}: {e}");
            process::exit(2);
        }
    };

    let mut emu = match Emulator::from_rom_bytes(&rom) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("Failed to parse ROM: {e}");
            process::exit(2);
        }
    };

    let auto_start: Vec<(usize, u8)> = args
        .get(3)
        .map(|s| {
            s.split(',')
                .filter_map(|v| {
                    let parts: Vec<&str> = v.trim().split(':').collect();
                    let f: usize = parts[0].parse().ok()?;
                    let b: u8 = parts.get(1).and_then(|x| x.parse().ok()).unwrap_or(0x08);
                    Some((f, b))
                })
                .collect()
        })
        .unwrap_or_default();

    for frame in 0..=max_frame {
        let btn = auto_start.iter()
            .find(|(f, _)| *f == frame)
            .map(|(_, b)| *b)
            .unwrap_or(0u8);
        emu.set_joy1_state(btn);
        emu.step_frame();
        if dump_frames.contains(&frame) {
            let fb = emu.framebuffer();
            let path = format!("/tmp/frame_{frame:05}.ppm");
            save_ppm(&path, 256, 240, fb);
            eprintln!("Saved {path}");
        }
    }
}
