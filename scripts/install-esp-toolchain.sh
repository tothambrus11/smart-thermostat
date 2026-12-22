#!/usr/bin/env bash
# Installs what the ESP8266 firmware (firmware/esp8266) builds with:
#   - Espressif's fork of Rust, which has the xtensa-esp8266-none-elf
#     target, as the rustup toolchain "esp";
#   - the xtensa-lx106-elf GCC, whose linker it uses.
# Every download is checked against a pinned hash.
#
#   scripts/install-esp-toolchain.sh [install dir, default ~/.local/esp]
#
# Then put <dir>/xtensa-lx106-elf/bin on PATH (the script prints it; in
# GitHub Actions it adds it to GITHUB_PATH).
set -euo pipefail

dir=${1:-$HOME/.local/esp}
cache=${ESP_CACHE:-$dir/downloads}
mkdir -p "$dir" "$cache"

RUST_VERSION=1.90.0.0
RUST_URL="https://github.com/esp-rs/rust-build/releases/download/v$RUST_VERSION/rust-$RUST_VERSION-x86_64-unknown-linux-gnu.tar.xz"
RUST_SHA256=1a61e888421574e41b83bdab36d4a98351aa62f575b555c1b49733669ac569c7
SRC_URL="https://github.com/esp-rs/rust-build/releases/download/v$RUST_VERSION/rust-src-$RUST_VERSION.tar.xz"
SRC_SHA256=06a4a40325f47ed286057233615dd6b53e738c5e7d404d93d4364ed9f64da599
GCC_URL="https://dl.espressif.com/dl/xtensa-lx106-elf-gcc8_4_0-esp-2020r3-linux-amd64.tar.gz"
GCC_SHA256=0a1804b5e2231c6db8b72af6bc2a0f9a5b6994cfba29956d412651109f13fe7e

fetch() { # url sha256 -> path
    local file="$cache/${1##*/}"
    if [[ ! -f "$file" ]] || ! echo "$2  $file" | sha256sum -c --quiet - 2>/dev/null; then
        echo "Downloading ${1##*/}..." >&2
        curl -fL --retry 4 --retry-delay 2 -o "$file.part" "$1"
        echo "$2  $file.part" | sha256sum -c --quiet -
        mv "$file.part" "$file"
    fi
    echo "$file"
}

toolchain="$dir/rust-$RUST_VERSION"
if [[ ! -x "$toolchain/bin/rustc" ]]; then
    work=$(mktemp -d)
    trap 'rm -rf "$work"' EXIT
    tar -xJf "$(fetch "$RUST_URL" "$RUST_SHA256")" -C "$work"
    tar -xJf "$(fetch "$SRC_URL" "$SRC_SHA256")" -C "$work"
    "$work"/rust-nightly-x86_64-unknown-linux-gnu/install.sh --prefix="$toolchain" \
        --without=rust-docs,rust-docs-json-preview --disable-ldconfig >/dev/null
    "$work"/rust-src-nightly/install.sh --prefix="$toolchain" --disable-ldconfig >/dev/null
fi
rustup toolchain link esp "$toolchain"

if [[ ! -x "$dir/xtensa-lx106-elf/bin/xtensa-lx106-elf-gcc" ]]; then
    tar -xzf "$(fetch "$GCC_URL" "$GCC_SHA256")" -C "$dir"
fi
bin="$dir/xtensa-lx106-elf/bin"
if [[ -n "${GITHUB_PATH:-}" ]]; then
    echo "$bin" >> "$GITHUB_PATH"
fi
echo "Installed the esp toolchain. Add the linker to PATH: export PATH=\"$bin:\$PATH\"" >&2
