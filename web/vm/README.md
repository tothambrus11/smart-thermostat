# Vendored: Yukibana's Linux runner

`run-linux.js`, `system.js`, `user.js`, `stdin.js` and `cpio.js` are copied
unchanged from [yukibana-cloud](https://github.com/tothambrus11/yukibana-cloud),
`light/packs/linux/src/` at commit `974f98d5b0b015304a4f9465031631505e52d235`.
They are MIT licensed (see the SPDX line in each file).

They boot Linux under QEMU compiled to WebAssembly and run one static ELF in
it, here the thermostat simulator (`crates/sim`). The VM itself (QEMU, the
kernel, the initrd and qboot) is not in this repository: `scripts/fetch-vm.sh`
downloads the pinned release and checks its hash. Those binaries carry their own
licences (GPL-2.0 for QEMU and Linux), which the build copies next to them.

To update: copy the five files from a newer commit, change the commit above,
and change the release and hash in `scripts/fetch-vm.sh` to the matching VM
build (`light/packs/linux/toolchains` names it).
