#!/usr/bin/env bash
# Builds the browser emulator into dist/web: the page, the simulator as a
# static x86_64 Linux binary, and the VM it runs in.
#
#   scripts/build-web.sh            # then: node scripts/serve.mjs dist/web
set -euo pipefail
cd "$(dirname "$0")/.."

out=dist/web
target=x86_64-unknown-linux-musl
cargo build --release --locked -p thermo-sim --target "$target"

rm -rf "$out"
mkdir -p "$out"
cp -r web/. "$out/"
rm -rf "$out/e2e" "$out/test-results" "$out/package.json" "$out/package-lock.json" "$out/node_modules"
install -m 644 "target/$target/release/thermo-sim" "$out/thermo-sim"
scripts/fetch-vm.sh "$out"
echo "Built $out" >&2
