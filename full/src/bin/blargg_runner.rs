use std::env;
use std::fs;
use std::process;

use famiemu::Emulator;

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        eprintln!("Usage: cargo run --bin blargg_runner -- <path/to/test.nes> [max_instructions]");
        process::exit(2);
    }

    let rom_path = &args[1];
    let max_instructions = args
        .get(2)
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(50_000_000);

    let rom = match fs::read(rom_path) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("Failed to read ROM {}: {}", rom_path, e);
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

    for _ in 0..max_instructions {
        emu.step_instruction();

        if emu.read_cpu_mem(0x6001) != 0xDE
            || emu.read_cpu_mem(0x6002) != 0xB0
            || emu.read_cpu_mem(0x6003) != 0x61
        {
            continue;
        }

        let status = emu.read_cpu_mem(0x6000);
        if status == 0x80 {
            continue;
        }

        let message = read_message(&emu);
        println!("status={status}");
        if !message.is_empty() {
            println!("message={message}");
        }

        if status == 0 {
            process::exit(0);
        } else {
            process::exit(1);
        }
    }

    eprintln!("Timed out after {} instructions", max_instructions);
    process::exit(124);
}

fn read_message(emu: &Emulator) -> String {
    let mut out = Vec::new();
    for addr in 0x6004..=0x61FF {
        let b = emu.read_cpu_mem(addr);
        if b == 0 {
            break;
        }
        if b.is_ascii_graphic() || b == b' ' {
            out.push(b);
        }
    }
    String::from_utf8_lossy(&out).trim().to_string()
}
