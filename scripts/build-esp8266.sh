#!/usr/bin/env bash
# Builds the ESP8266 firmware and its flash images:
#   dist/esp8266/thermo-esp8266-0x00000.bin  (RAM segments, at flash 0x0)
#   dist/esp8266/thermo-esp8266-0x10000.bin  (code, at flash 0x10000)
#
# Needs the toolchain from scripts/install-esp-toolchain.sh and esptool
# (pip install esptool). Flash with:
#   esptool.py --chip esp8266 write_flash --flash_mode dio --flash_size 4MB \
#       0x0 dist/esp8266/thermo-esp8266-0x00000.bin 0x10000 dist/esp8266/thermo-esp8266-0x10000.bin
set -euo pipefail
cd "$(dirname "$0")/.."

(cd firmware/esp8266 && cargo build --release --locked)
elf=firmware/esp8266/target/xtensa-esp8266-none-elf/release/thermo-esp8266
out=dist/esp8266
mkdir -p "$out"
cp "$elf" "$out/thermo-esp8266.elf"
esptool.py --chip esp8266 elf2image --flash_mode dio --flash_size 4MB --flash_freq 40m \
    -o "$out/thermo-esp8266-" "$elf"
xtensa-lx106-elf-size "$elf"
