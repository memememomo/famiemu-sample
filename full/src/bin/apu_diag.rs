use std::env;
use std::fs;
use std::process;

use famiemu::Emulator;

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        eprintln!("Usage: cargo run --bin apu_diag -- <path/to/rom.nes> [frames]");
        process::exit(2);
    }

    let rom_path = &args[1];
    let num_frames: usize = args
        .get(2)
        .and_then(|s| s.parse().ok())
        .unwrap_or(600);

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

    println!("frame,ch,enabled,length,timer,volume,level,mute_reason");

    for frame in 0..num_frames {
        emu.step_frame();
        let diag = emu.apu_diagnose();
        for ch in &diag.channels {
            println!(
                "{},{},{},{},{},{},{},{}",
                frame,
                ch.name,
                ch.enabled as u8,
                ch.length_counter,
                ch.timer_reload,
                ch.volume,
                ch.digital_level,
                ch.mute_reason,
            );
        }
    }
}
