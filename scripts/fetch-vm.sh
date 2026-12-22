#!/usr/bin/env bash
# Downloads the QEMU-WebAssembly Linux VM the browser emulator runs in
# (from yukibana-cloud's releases), checks its hash, and unpacks the x86_64
# system-emulation files into $1/vm/x86_64 with their licences in $1/vm.
#
#   scripts/fetch-vm.sh dist/web
#
# The archive lists its files as ./path.
# The archive is cached in ${VM_CACHE:-.cache/vm}.
set -euo pipefail

URL="https://github.com/tothambrus11/yukibana-cloud/releases/download/light-toolchains/toolchain-linux-vm-b8b0b1eeafd777b5ad83c8ba61c320dfe8ad0ecb.tar.zst"
SHA256="be18d267f1db647479509908b8e414f398d4959c8ba407f1f2df8bbc43e4a098"
FILES=(vm/x86_64/qemu-system-x86_64.mjs vm/x86_64/qemu-system-x86_64.wasm vm/x86_64/kernel vm/x86_64/initrd vm/x86_64/qboot.rom
       LICENSE-linux.txt LICENSE-qemu.txt LICENSE-qboot.txt)

out=${1:?usage: fetch-vm.sh <output dir>}
cache=${VM_CACHE:-.cache/vm}
archive="$cache/${URL##*/}"
mkdir -p "$cache"

if [[ ! -f "$archive" ]] || ! echo "$SHA256  $archive" | sha256sum -c --quiet - 2>/dev/null; then
    echo "Downloading the VM (about 40 MB)..." >&2
    curl -fL --retry 4 --retry-delay 2 -o "$archive.part" "$URL"
    echo "$SHA256  $archive.part" | sha256sum -c --quiet -
    mv "$archive.part" "$archive"
fi

unpack=$(mktemp -d)
trap 'rm -rf "$unpack"' EXIT
if command -v zstd >/dev/null; then
    zstd -dc "$archive" | tar -x -C "$unpack" "${FILES[@]/#/./}"
else
    python3 -c 'import sys, zstandard; zstandard.ZstdDecompressor().copy_stream(open(sys.argv[1], "rb"), sys.stdout.buffer)' "$archive" \
        | tar -x -C "$unpack" "${FILES[@]/#/./}"
fi

mkdir -p "$out/vm/x86_64"
for f in "${FILES[@]}"; do
    case $f in
        vm/*) install -m 644 "$unpack/$f" "$out/$f" ;;
        *) install -m 644 "$unpack/$f" "$out/vm/$f" ;;
    esac
done
echo "VM files in $out/vm" >&2
