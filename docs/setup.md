# Setting up a development machine

What each part of the project needs:

| To | You need |
|----|----------|
| run the tests and the emulator suites, lint, build the device crates | Rust through rustup: `rust-toolchain.toml` picks the version, rustfmt, clippy and the targets |
| build the browser emulator and run its tests | Linux (the page runs a Linux build of the simulator), Node 22, curl and zstd |
| build the ESP8266 firmware | x86_64 Linux, for Espressif's Rust toolchain and linker (`scripts/install-esp-toolchain.sh`), and esptool |
| flash the board | esptool, on any system |
| regenerate the fonts (`tools/fontgen.py`) | Python with the pinned Pillow of `tools/requirements.txt`, and the DejaVu 2.37 fonts |

Pick one:

- **[Ubuntu](#ubuntu)**: everything.
- **[Windows with WSL](#windows-with-wsl)**: everything. It is Ubuntu inside Windows, and the recommended way on Windows.
- **[Windows](#windows)** without WSL: the Rust parts (tests, emulator, lints) and flashing; not the browser emulator or the firmware build.
- **[Dev container](#dev-container)**: everything, in Docker, with nothing to install but Docker and VS Code (or in a GitHub Codespace).

## Ubuntu

Tested on Ubuntu 24.04; other recent Debian and Ubuntu releases work the same
way.

System packages (a C compiler and linker for Rust, curl, git, Python's venv,
zstd, and the fonts that `tools/fontgen.py` renders):

```bash
sudo apt update && sudo apt install -y build-essential curl git python3-venv zstd fonts-dejavu-core
```

Rust, through rustup (the toolchain itself comes in the next steps):

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --default-toolchain none
```

```bash
source "$HOME/.cargo/env"
```

The project, and the toolchain, components and targets it asks for:

```bash
git clone https://github.com/tothambrus11/smart-thermostat.git && cd smart-thermostat
```

```bash
rustup toolchain install
```

```bash
cargo test --workspace
```

That runs every Rust test, the emulator suites included. Then, from the
repository:

**The browser emulator.** Node 22, from NodeSource (Ubuntu's own `nodejs` is
too old for the test runner):

```bash
curl -fsSL https://deb.nodesource.com/setup_22.x | sudo -E bash - && sudo apt install -y nodejs
```

```bash
scripts/build-web.sh && node scripts/serve.mjs dist/web
```

and open http://localhost:8080/. Its tests, with Playwright's Chromium and
the libraries it needs:

```bash
cd web && npm ci && npx playwright install --with-deps chromium && npm test
```

**The Python tools** (esptool, and Pillow for the font generator), in `.venv`:

```bash
python3 -m venv .venv && .venv/bin/pip install -r tools/requirements.txt
```

```bash
source .venv/bin/activate
```

**The ESP8266 firmware.** Espressif's Rust toolchain and the Xtensa linker go
to `~/.local/esp` (about 400 MB); put the linker on `PATH`, here and in
`~/.bashrc`:

```bash
scripts/install-esp-toolchain.sh
```

```bash
echo 'export PATH="$HOME/.local/esp/xtensa-lx106-elf/bin:$PATH"' >> ~/.bashrc && source ~/.bashrc
```

```bash
scripts/build-esp8266.sh
```

The images are in `dist/esp8266`. To flash, your user needs the serial port:
join the `dialout` group once, then log out and in again.

```bash
sudo usermod -aG dialout "$USER"
```

The Wemos D1 mini shows up as `/dev/ttyUSB0` (its USB chip is a CH340; `ls
/dev/ttyUSB*` before and after plugging it in tells which). With `.venv`
active:

```bash
esptool.py --chip esp8266 --port /dev/ttyUSB0 write_flash --flash_mode dio --flash_size 4MB 0x0 dist/esp8266/thermo-esp8266-0x00000.bin 0x10000 dist/esp8266/thermo-esp8266-0x10000.bin
```

## Windows with WSL

WSL runs Ubuntu inside Windows 10 or 11, so the whole project builds as on
Ubuntu.

1. In PowerShell as administrator, install WSL with Ubuntu 24.04, then
   restart Windows if it asks. The first start of Ubuntu asks for a Linux
   user name and password.

   ```powershell
   wsl --install -d Ubuntu-24.04
   ```

2. In the Ubuntu terminal, follow [Ubuntu](#ubuntu) from the start. Clone the
   project into your Linux home directory (`~`), not under `/mnt/c`: there
   builds are many times slower, and Windows' file system loses the scripts'
   executable bits.

3. Edit with VS Code and its WSL extension: `code .` in the repository opens
   it.

4. The browser emulator: run `node scripts/serve.mjs dist/web` in Ubuntu and
   open http://localhost:8080/ in a Windows browser; WSL forwards `localhost`
   to Ubuntu. If the page does not open, turn on mirrored networking (Windows
   11): put these lines in `%UserProfile%\.wslconfig`, then run
   `wsl --shutdown` and start Ubuntu again.

   ```ini
   [wsl2]
   networkingMode=mirrored
   ```

5. Flashing. USB devices stay with Windows, so the simplest way is to build
   in WSL and flash from Windows. Install Python and esptool on Windows
   (`winget install --id Python.Python.3.12`, then in a new window
   `py -m pip install esptool==4.8.1`), find the board's port (see
   [Windows](#windows), *Flashing*), and give esptool the images through
   `\\wsl.localhost`:

   ```powershell
   py -m esptool --chip esp8266 --port COM3 write_flash --flash_mode dio --flash_size 4MB 0x0 \\wsl.localhost\Ubuntu-24.04\home\YOU\smart-thermostat\dist\esp8266\thermo-esp8266-0x00000.bin 0x10000 \\wsl.localhost\Ubuntu-24.04\home\YOU\smart-thermostat\dist\esp8266\thermo-esp8266-0x10000.bin
   ```

   with your Linux user name for `YOU` and the board's port for `COM3`.
   Alternatively, [usbipd-win](https://github.com/dorssel/usbipd-win) hands
   the board to WSL, where it is `/dev/ttyUSB0`: `winget install usbipd`, then
   in PowerShell as administrator `usbipd list`, `usbipd bind --busid <id>`
   and `usbipd attach --wsl --busid <id>` (the last one again after each
   replug).

## Windows

Without WSL, Windows runs the Rust side: all the tests and emulator suites,
clippy, rustfmt, the `no_std` builds and the simulator. The browser emulator
(whose page runs a Linux build of the simulator) and the ESP8266 firmware
(whose toolchain is installed for Linux) need [WSL](#windows-with-wsl) or the
[dev container](#dev-container).

In PowerShell, install the Visual Studio C++ build tools (Rust's linker on
Windows), rustup, Git and Python:

```powershell
winget install --id Microsoft.VisualStudio.2022.BuildTools --override "--quiet --wait --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
```

```powershell
winget install --id Rustlang.Rustup
```

```powershell
winget install --id Git.Git
```

```powershell
winget install --id Python.Python.3.12
```

Then, in a new PowerShell window (so that it finds the new programs):

```powershell
git clone https://github.com/tothambrus11/smart-thermostat.git; cd smart-thermostat
```

```powershell
rustup toolchain install
```

```powershell
cargo test --workspace
```

The repository's `.gitattributes` checks files out with LF line endings on
Windows too, as the scripts and the generated files need.

**Flashing.** Install esptool into `.venv`:

```powershell
py -m venv .venv; .venv\Scripts\pip install -r tools\requirements.txt
```

Plug the board in; Device Manager, under *Ports (COM & LPT)*, shows its port
as *USB-SERIAL CH340 (COMn)*. If it is missing, install the CH340 driver from
the chip's maker, WCH. Then, with images built in WSL, the dev container or
CI (the `thermo-esp8266` artifact of a CI run) in `dist\esp8266`:

```powershell
.venv\Scripts\python -m esptool --chip esp8266 --port COM3 write_flash --flash_mode dio --flash_size 4MB 0x0 dist\esp8266\thermo-esp8266-0x00000.bin 0x10000 dist\esp8266\thermo-esp8266-0x10000.bin
```

## Dev container

[`.devcontainer`](../.devcontainer) describes a Debian container with Rust
and the repository's targets, Node 22 and Playwright's Chromium, the Python
tools in `.venv`, and, on x86_64 machines, the ESP8266 toolchain. Its
`setup.sh` installs them when the container is created (the first time takes
about ten minutes).

- **VS Code**: install Docker (Docker Desktop on Windows and macOS, Docker
  Engine on Linux) and the Dev Containers extension, open the repository, and
  choose *Reopen in Container*. On Windows, keep the repository in WSL (see
  above) rather than on `C:`, which makes the container's builds slow.
- **GitHub Codespaces**: *Code* > *Codespaces* > *Create codespace* on the
  repository's page.
- **The command line**: with the
  [Dev Container CLI](https://github.com/devcontainers/cli),
  `devcontainer up --workspace-folder .`, then
  `devcontainer exec --workspace-folder . cargo test --workspace`.

Port 8080 is forwarded, so `node scripts/serve.mjs dist/web` in the container
serves the emulator to http://localhost:8080/ on your machine.

On Apple Silicon and other ARM machines the container runs, but without the
ESP8266 toolchain, which Espressif builds for x86_64 only: build the firmware
on an x86_64 machine or take the images from CI.

Containers do not see USB devices on Windows and macOS. To flash, run esptool
on the machine itself (see [Windows](#windows), *Flashing*; on macOS,
`pip install -r tools/requirements.txt` in a venv, and the board's port is
`/dev/cu.wchusbserial…` or `/dev/cu.usbserial-…`). On Linux you can pass the board through by adding
`"runArgs": ["--device=/dev/ttyUSB0"]` to `devcontainer.json` locally.
