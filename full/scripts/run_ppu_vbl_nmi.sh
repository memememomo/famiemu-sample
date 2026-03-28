#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
ROM_DIR="$ROOT_DIR/test-roms"

mkdir -p "$ROM_DIR"

roms=(
  01-vbl_basics
  02-vbl_set_time
  03-vbl_clear_time
  04-nmi_control
  05-nmi_timing
  06-suppression
  07-nmi_on_timing
  08-nmi_off_timing
  09-even_odd_frames
  10-even_odd_timing
)

for name in "${roms[@]}"; do
  url="https://raw.githubusercontent.com/christopherpow/nes-test-roms/master/ppu_vbl_nmi/rom_singles/${name}.nes"
  curl -L --fail -o "$ROM_DIR/${name}.nes" "$url" >/dev/null 2>&1
  echo "== ${name}.nes =="
  cargo run --quiet --bin blargg_runner -- "$ROM_DIR/${name}.nes" 80000000 || true
done
