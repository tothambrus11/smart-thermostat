# Processeus Smart thermostat
![image of the thermostat](picture.jpg)

Read more on my website at https://johetajava.hu/en/post/smart-therm
Hungarian version: https://johetajava.hu/hu/post/smart-therm

If you would like to contribute to this project, feel free to contact me at ambrus@johetajava.hu

---

This is the thermostat's firmware rewritten in Rust. Everything that the
device does can be done from its own screen and two buttons, and the same code
runs on the ESP8266, in an emulator under test, and in your browser.

**Try it:** the CI publishes the browser emulator to GitHub Pages
(`https://tothambrus11.github.io/smart-thermostat/` once Pages is enabled with
"GitHub Actions" as its source). It boots Linux under QEMU compiled to
WebAssembly and runs the real firmware on emulated hardware; you turn the knob
with the mouse wheel and press the buttons with the mouse or keyboard.

## Hardware

A Wemos D1 mini (ESP8266, 4 MB flash) with, on one I2C bus:

| Part | Address | Notes |
|------|---------|-------|
| SSD1306 OLED, 128×64 | 0x3C | |
| HTU21D thermometer | 0x40 | |
| DS3231 real-time clock | 0x68 | a DS1307 (Wemos RTC shield) also works: set `rtc_chip` |

| Pin | GPIO | Connected to |
|-----|------|--------------|
| D1 | 5 | I2C SCL |
| D2 | 4 | I2C SDA |
| D4 | 2 | MODE button to ground |
| D5 | 14 | encoder A |
| D6 | 12 | encoder B |
| D7 | 13 | encoder push button to ground |
| D8 | 15 | relay driver (high = heating) |

This is the wiring of the original Arduino firmware, which is kept in
[`legacy/`](legacy). Points to watch:

- D4 and D8 are boot-mode pins. Holding MODE while the board resets stops it
  from booting, and the relay input must not pull D8 high (drive the relay
  through a transistor rather than an opto-isolated module with its own
  pull-up).
- The ESP8266 is not 5 V tolerant. Many DS3231 boards pull SDA and SCL up to
  their supply, so power them from 3.3 V.
- With a DS1307 the whole bus runs at 100 kHz, as that chip requires.

## Using it

The knob (a rotary encoder with a push button) and the MODE button:

| On the home screen | |
|---|---|
| Turn the knob | change the temperature in effect now (the active interval's, or the normal temperature) |
| Press the knob | open the menu (or the PIN prompt when locked) |
| Press MODE | night mode on or off until the next night/day boundary |

| In menus and editors | |
|---|---|
| Turn | move, or change the value being edited (fast turns change numbers by 5 steps) |
| Press | open, edit, confirm, next field |
| Press MODE | back or cancel |
| Hold MODE | home |

The menu: **Schedule** (the night interval and up to 11 more: enable,
temperature, repeat daily/weekly/once, days, start and end, move up/down,
delete; *Add interval*), **Normal temp**, **Clock**,
**Display** (brightness, dim after), **Heating** (hysteresis, sensor
offset), **Security** (PIN lock, change PIN, reset PIN), **Language**
(English or Magyar), **Information** (version, uptime, sensor, clock,
storage, relay, heating statistics) and **Factory reset** (which keeps the
language).

Every text on the screen comes from one table per language
([`crates/app/src/lang.rs`](crates/app/src/lang.rs)); a test checks that each
language's texts fit their places on the 128×64 screen and that the fonts have
all their letters. To add a language, add a `Language` variant in
`crates/core/src/settings.rs` and a `Strings` table.

With the PIN lock on, the menu, the knob and MODE ask for the 4-digit PIN; the
device locks again after a minute without input. Three wrong PINs lock the
prompt for 30 s. If the PIN is forgotten, hold MODE for 10 s on the PIN
prompt: that turns the lock off (it does not touch the schedule or settings).

Safety: the heating is off whenever the thermometer fails or its reading is
older than 30 s, and the relay keeps minimum on and off times (also after a
reboot). Settings survive power cuts: they are written alternately to two
flash sectors with a checksum, so a cut during a save leaves the previous
copy. The hardware watchdog restarts a hung device.

Compared with the Arduino version, WiFi and the web interface are gone: there
is no maintained Rust networking stack for the ESP8266, and the clock chip
keeps the time without NTP.

## The code

| Crate | What it is |
|-------|-----------|
| [`crates/gfx`](crates/gfx) | drawing library: frame buffer, shapes, bitmap fonts and icons (`no_std`) |
| [`crates/core`](crates/core) | the thermostat itself: time, schedule, night mode, regulator, settings, power-safe storage (`no_std`) |
| [`crates/drivers`](crates/drivers) | SSD1306, HTU21D, DS3231/DS1307, bit-banged I2C, encoder, buttons (`no_std`, embedded-hal 1.0) |
| [`crates/app`](crates/app) | the user interface: screens, menus, editors, PIN, gestures (`no_std`) |
| [`crates/firmware`](crates/firmware) | the device's main loop over a `Board` trait (`no_std`) |
| [`firmware/esp8266`](firmware/esp8266) | the Wemos D1 mini board: startup, pins, clock, watchdog, flash |
| [`crates/emulator`](crates/emulator) | the board in software: I2C at the bit level, chip models, buttons with contact bounce, flash with power cuts, a heated room |
| [`crates/sim`](crates/sim) | the emulator in real time with a line protocol, for the browser |
| [`crates/wasm`](crates/wasm) | the simulator as a WebAssembly module the page runs directly |
| [`web`](web) | the browser emulator page and its end-to-end tests |

`tools/fontgen.py` and `tools/icongen.py` generate the fonts and icons.

## Building and testing

[`docs/setup.md`](docs/setup.md) sets up a machine: Ubuntu, Windows with WSL,
Windows, or the dev container in [`.devcontainer`](.devcontainer), which has
everything installed. Then

```bash
cargo test --workspace
```

runs the unit tests and the emulator suites: the real firmware boots on the
emulated board and is driven through its buttons while the tests read the
screen, the relay and the flash. Snapshot tests keep the screens' look
(`UPDATE_SNAPSHOTS=1` rewrites them).

The browser emulator (needs Node 22):

```bash
scripts/build-web.sh
```

```bash
node scripts/serve.mjs dist/web
```

and open http://127.0.0.1:8080/. The page runs the simulator in Linux under
QEMU when it can make itself cross-origin isolated (with the headers above, or
its service worker on GitHub Pages). Elsewhere, such as in a sandboxed frame,
or with `#direct` at the end of the address, it runs the same Rust code
compiled straight to WebAssembly (`crates/wasm`, 240 KB instead of the VM's
20 MB). Its end-to-end tests (`npm test` rebuilds the page first):

```bash
cd web && npm ci && npx playwright install chromium && npm test
```

The ESP8266 firmware needs Espressif's Rust toolchain, which
`scripts/install-esp-toolchain.sh` installs (with the Xtensa linker), and
esptool, which `tools/requirements.txt` pins with the font generator's
Pillow:

```bash
scripts/install-esp-toolchain.sh && export PATH="$HOME/.local/esp/xtensa-lx106-elf/bin:$PATH"
```

```bash
python3 -m venv .venv && .venv/bin/pip install -r tools/requirements.txt && source .venv/bin/activate
```

```bash
scripts/build-esp8266.sh
```

```bash
esptool.py --chip esp8266 write_flash --flash_mode dio --flash_size 4MB 0x0 dist/esp8266/thermo-esp8266-0x00000.bin 0x10000 dist/esp8266/thermo-esp8266-0x10000.bin
```

The board crate has not yet been tried on a real board; everything above it
is covered by the emulator suites.

CI (`.github/workflows/ci.yml`) checks formatting and clippy, runs all tests
on Linux and Windows, builds the device crates without `std`, builds the ESP8266 images, runs the
browser tests, and publishes the emulator to GitHub Pages from `master`.
