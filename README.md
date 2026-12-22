# Tongfang Control Centre

A native Linux control centre for Tongfang/AiStone laptops, written in Rust.
It replaces my earlier Python/GTK4 control centre, which is now deprecated.

It controls fans, power profiles, the RGB keyboard, external RGB devices and
battery tuning through the Embedded Controller (EC), ACPI/WMI, HID and sysfs,
from one native app with no browser layer.

> ⚠️ **Hardware warning:** this software writes to the EC and calls ACPI
> methods. Every EC address in it is calibrated to one machine, a Tongfang/AiStone
> **X6RP57TW** (XMG PRO 16 VE). **Do not assume it is safe on another laptop.**

---

## Features

* 🌀 **Performance modes:** Office, Gaming and Turbo, written the way the
  Windows Control Center writes them
* 🌬️ **Fan speed slider:** Auto, a minimum speed under the mode's curve, or Max
  (fan boost)
* 🧩 **BIOS page:** show or hide the CPU Advanced Performance Menu; see the
  other hidden firmware settings
* 🛠️ **Custom mode:** five named profiles with PL1/PL2/PL4, CPU temperature
  limit, fan switch speed, fan curve and optional GPU clock offsets
* 🚀 **GPU:** Turbo "OC ON" (core +150 MHz) and profile offsets, set through
  [LACT](https://github.com/ilya-zlobintsev/LACT); your own offsets come back
  when you choose another mode in the app (not with the laptop's mode button)
* 🔌 **Battery protection:** High capacity, Balanced or Stationary
* 🔋 **Battery saver:** reversible power-saving steps, run on demand
* 💡 **Built-in keyboard RGB** (ITE 8291): click or drag to paint keys,
  brightness, the vendor's nine effects
* ⌨️ **External RGB devices:** Redragon K552 and Logitech G502 HERO
* 🎮 **GPU telemetry** via NVML, with an `nvidia-smi` fallback
* 💾 **Profiles:** save and restore colour state across all devices
* 🖥️ **Native egui window:** Performance, Custom, Keyboard, Battery,
  Devices and BIOS pages
* 🧾 **Commands:** `control-center status` and friends, for scripts and desktop shells
* 🔄 **One service** (a `--user` unit) that does the hardware work: the system
  power profile follows the mode, on battery it saves power, the mode button and
  light keys work with the window closed

```text
control-center status | watch | describe
control-center profile office|gaming|turbo     (balanced means gaming)
control-center profile custom                  (last applied in the app)
control-center fan auto|boost|0-100           (never slower than this)
control-center kbd-brightness 0-50
control-center kbd-color R G B                 (each 0-50)
control-center kbd-effect NAME [SPEED]         (speed 1-10)
```

A mode change takes about a second: some 110 writes straight to the EC's RAM
(`\_SB.INOU`), 1 ms apart.

---

## Supported hardware

| Component           | Hardware                                          |
| ------------------- | ------------------------------------------------- |
| Laptop              | Tongfang/AiStone X6RP57TW (Uniwill PH6PRxx)       |
| CPU / GPU           | Intel i9-14900HX / NVIDIA RTX 5070 Ti             |
| Embedded Controller | ITE IT5570E                                       |
| Keyboard RGB        | ITE 8291                                          |
| External keyboard   | Redragon K552                                     |
| Mouse               | Logitech G502 HERO                                |

The EC register map, ACPI methods and fan registers differ between Tongfang
chassis and firmware versions. Addresses from the mainline kernel
`uniwill-laptop` driver target a different chassis variant and do **not** work
here. If you have another Tongfang-based laptop, **do not run the EC writes
from this project blindly.**

### Validation status

The vendor's writes were recorded on a pretend EC, then tried on this laptop
with `tools/ec-try`: fan boost, Office, Turbo, Gaming, custom power limits and a
custom curve worked. The app sends the same bytes (compared one by one), but its
own binaries, the battery protection modes, the temperature limit, the fan
switch speed and the GPU offsets have **not** been tried on the hardware yet. Keyboard, K552 and battery saver worked before this rewrite; the
G502 has not been tried.

---

## Architecture

See [`ARCHITECTURE.md`](ARCHITECTURE.md).

---

## EC window layout

The 256-byte read-only window is EC page `0x0400` (offset N = `0x0400+N`).

| Offset | Meaning |
|---|---|
| `0x64/0x65` | CPU fan RPM, high byte first |
| `0x6C/0x6D` | GPU fan RPM, high byte first |
| `0x6A/0x6B` | PL1 / PL2 in force, watts |
| `0x8D` | data byte of the last EC command, not a mode |

| PL1 PL2 | Mode |
|---|---|
| `23 23` | Battery |
| `2D 2D` | Office |
| `4B ..` or `2B ..` | Gaming |
| `91 91` | Turbo |

## Known limits

1. The mode button changes the EC itself, and this app only shows it. It does
   nothing while custom mode or a slider speed is on: the fan curve needs the EC to believe a
   Control Center is running, which also hands the button to software. Choose
   Office, Gaming or Turbo to get the button back.
2. GPU power boost, fan switch speed and the keyboard/screen switches of the
   vendor app are recorded but not offered.

---

## Installation

```bash
# Arch build dependencies
sudo pacman -S --needed base-devel pkgconf libusb hidapi libxkbcommon libxcb libxkbcommon-x11

git clone https://github.com/Aineasg/Tongfang-control-centre.git
cd Tongfang-control-centre
cargo build --workspace --release
```

Load the kernel modules:

```bash
sudo modprobe acpi_call
sudo modprobe ec_sys write_support=1
```

Then follow **`system/README.md`**. It installs the module autoload, the
**critical** `hid-ite8291r3` blacklist (it prevents a boot freeze on this
chassis), the udev rule, and the service that lets your user (through the
`hwctl` group) reach the EC without `sudo`. It also covers the optional
service (`system/install-service.sh`).

Check the readings first; `status` changes nothing:

```bash
cargo run --release -- status
```

Then start the app. Always use a release build, because a debug build of an
immediate-mode GUI redraws noticeably slower:

```bash
cargo run --release
```

---

## Safety

Incorrect EC writes can change fan behaviour, power limits, charging and RGB
state, or leave firmware-controlled state unexpected. The EC's own thermal
protection runs independently of this app.

Before porting to another machine:

1. Identify the exact model and EC chip.
2. Capture the EC state (`cargo run -p ec-hal --example ec_snapshot`).
3. Change one setting at a time and diff (`ec_diff`).
4. Validate reads before attempting any write.
5. Keep a recovery path available.

Never copy an EC register map from another Tongfang model blindly.

---

## Documentation

| File | Contents |
|---|---|
| `docs/BATTERY_OPTIMIZER.md` | the 13 battery steps and how each is reverted |
| `docs/BIOS_OC_MAILBOX.md` | the BIOS setup inventory and the overclocking mailbox |
| `docs/PARITY_GAP.md` | feature parity with the vendor's Windows Control Center |
| `docs/WMI_AND_EC_FINDINGS.md` | WMI methods and EC findings |
| `docs/WMI_AND_EC_FINDINGS.status.md` | validation status of those findings |
| `docs/DEVELOPMENT.md` | build, test and lint commands |
| `system/README.md` | system install and power-profile sync |
| `ARCHITECTURE.md` | what each module does |

## Development

```bash
cargo fmt --all
cargo clippy --workspace --all-targets
cargo test --workspace
```

## Contributing

Hardware validation, EC reverse engineering and support for other Tongfang
models are all welcome. If you add a laptop, document the exact model, EC
chip, BIOS and kernel version, the registers you found and how you validated
them. Do not submit unverified EC writes as universally safe.

## Licence

[GNU General Public License v2.0](LICENSE). The Logitech G502 driver
(`crates/rgb-devices/src/logitech_g502.rs`) is derived from OpenRGB and keeps
its OpenRGB attribution and licence.

This software comes with **no warranty**. Low-level hardware control is at
your own risk.

---

*Built by Aineasg.*
