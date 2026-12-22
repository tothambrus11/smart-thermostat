#!/usr/bin/env bash
# Runs once when the dev container is created (postCreateCommand), as the
# container's user, in the repository. Safe to run again.
set -euo pipefail
cd "$(dirname "$0")/.."

echo "== System packages: zstd for the VM archive, DejaVu for tools/fontgen.py, venv"
sudo apt-get update -qq
sudo apt-get install -y -qq --no-install-recommends zstd fonts-dejavu-core python3-venv >/dev/null

echo "== Rust: the toolchain, components and targets of rust-toolchain.toml"
rustup toolchain install

echo "== The Python tools (esptool, Pillow) in .venv"
python3 -m venv .venv
.venv/bin/pip install -q -r tools/requirements.txt

echo "== The browser tests: Playwright and its Chromium"
(cd web && npm ci && npx playwright install --with-deps chromium)

# Espressif ships its Rust toolchain and the Xtensa linker for x86_64 Linux
# only (as scripts/install-esp-toolchain.sh fetches them).
if [[ $(uname -m) == x86_64 ]]; then
    echo "== The ESP8266 toolchain (about 400 MB)"
    scripts/install-esp-toolchain.sh
else
    echo "== Skipped the ESP8266 toolchain: it is built for x86_64 only, this is $(uname -m)"
fi

echo "Ready. Try: cargo test --workspace"
