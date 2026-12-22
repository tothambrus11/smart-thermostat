#!/usr/bin/env bash
# Builds the browser emulator into dist/web: the page, the simulator as a
# static x86_64 Linux binary and the VM it runs in, and the simulator as a
# WebAssembly module for browsers or frames that cannot run the VM.
#
#   scripts/build-web.sh            # then: node scripts/serve.mjs dist/web
set -euo pipefail
cd "$(dirname "$0")/.."

out=dist/web
target=x86_64-unknown-linux-musl
cargo build --release --locked -p thermo-sim --target "$target"
# The same code for the page itself, where the VM cannot run.
cargo build --release --locked -p thermo-wasm --target wasm32-unknown-unknown

rm -rf "$out"
mkdir -p "$out"
cp -r web/. "$out/"
rm -rf "$out/e2e" "$out/test-results" "$out/package.json" "$out/package-lock.json" "$out/node_modules"
install -m 644 "target/$target/release/thermo-sim" "$out/thermo-sim"
install -m 644 target/wasm32-unknown-unknown/release/thermo_wasm.wasm "$out/thermo.wasm"
scripts/fetch-vm.sh "$out"
echo "Built $out" >&2
