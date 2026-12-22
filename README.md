# Tongfang Control Centre

A native Linux control centre for Tongfang/AiStone laptops, written in Rust.
It replaces my earlier Python/GTK4 control centre, which is now deprecated.

It controls fans, power profiles, the RGB keyboard, external RGB devices and
battery tuning through the Embedded Controller (EC), ACPI/WMI, HID and sysfs,
from one native program with no browser layer: a background service that does
the hardware work, and a window and commands that talk to it.

<img src="docs/screenshots/performance.png" alt="The Performance page: Office, Balanced, Turbo and Custom, live temperatures and fan speeds, and the fan speed slider" width="900">

> ⚠️ **Hardware warning:** this software writes to the EC and calls ACPI
> methods. Every EC address in it is calibrated to one machine, a Tongfang/AiStone
> **X6RP57TW** (XMG PRO 16 VE). On any other model it refuses to write to the EC or
> the firmware, and `control-center status` says why. **Do not work around that
> without checking your own laptop's values first.**

---

## What's new (December 2026)

* **One program, one service.** `control-center` replaces the separate window,
  command-line and power-sync programs. Hotkeys, animations and battery savings
  keep working with the window closed.
* **Custom mode with five named profiles:** power limits, temperature limit, fan
  curve and optional GPU clock offsets.
* **The laptop's mode button** goes Office, Balanced, Turbo, then a saved profile.
* **A notification for every mode change**, whoever made it.
* **Faster:** a mode change shows at once and takes about a second to write.
* **Safer:** no EC or firmware writes on a laptop model that was not tested.
* **All settings in one database**, with every save kept as a version. Older
  settings are imported once.
* **Light in the background:** nothing is polled while the window is hidden, and a
  sleeping NVIDIA card is not woken.

The full list is in [`CHANGELOG.md`](CHANGELOG.md).

## Features

* 🌀 **Performance modes:** Office, Balanced and Turbo, written the way the
  Windows Control Center writes them (it calls Balanced "Gaming")
* 🌬️ **Fan speed slider:** Auto, a minimum speed under the mode's curve, or Max
  (fan boost)
* 🛠️ **Custom mode:** five named profiles with PL1/PL2/PL4, CPU temperature
  limit, delay between fan speed steps, one fan curve or separate CPU and GPU
  curves, and optional GPU clock offsets. A curve at 100% everywhere runs the fans
  at their true maximum
* 🔘 **Mode button:** Office, Balanced, Turbo, then your saved profile named
  "Gaming" on mains or "Battery_Mode" on battery
* 🚀 **GPU:** Turbo can also overclock (core +150 MHz), and profiles can carry
  offsets, both set through [LACT](https://github.com/ilya-zlobintsev/LACT). Your own offsets come back
  when you choose another mode
* 🔋 **On battery** the service caps the CPU at 2.1 GHz, switches most cores off,
  drops the built-in screen to 60 Hz (Hyprland only) and saves PCIe and audio power. All of
  it is undone on mains
* 🪫 **Battery saver:** deeper power-saving steps, run on demand and reversible
* 🔌 **Battery protection:** High capacity, Balanced or Stationary
* 💡 **Built-in keyboard RGB** (ITE 8291): click or drag to paint keys, colour
  whole groups, the vendor's nine effects, the app's own animations, the light
  keys, and one colour or effect kept as the start-up light
* ⌨️ **External RGB devices:** Redragon K552 and Logitech G502 HERO
* 🧩 **BIOS page:** show or hide the CPU Advanced Performance Menu; see the
  other hidden firmware settings
* 🔄 **Follows the desktop:** the system power profile follows the mode, and a
  profile picked elsewhere changes the mode
* 🎮 **GPU telemetry** via NVML, with an `nvidia-smi` fallback
* 💾 **Profiles:** save and restore colour state across all devices
* 🧾 **Commands** that print JSON, for scripts and desktop shells

<table>
<tr>
<td width="50%"><img src="docs/screenshots/custom.png" alt="The Custom page"><br><sub><b>Custom</b>: power limits, temperature limit and fan curve</sub></td>
<td width="50%"><img src="docs/screenshots/keyboard.png" alt="The Keyboard page"><br><sub><b>Keyboard</b>: paint keys, groups or the whole keyboard</sub></td>
</tr>
<tr>
<td><img src="docs/screenshots/devices.png" alt="The Devices page"><br><sub><b>Devices</b>: external keyboard and mouse lighting</sub></td>
<td></td>
</tr>
</table>

<sub>The readings in these pictures are examples.</sub>

```text
control-center                                 (opens the window)
control-center daemon                          (the service)
control-center status | watch | describe       (status only reads)
control-center events [--codes]                (shows what a hotkey sends)
control-center profile office|balanced|turbo
control-center profile custom [0-4]            (no number: last applied)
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

The vendor's writes were recorded on a pretend EC, and the app sends the same
bytes (compared one by one).

| Tried on the laptop | Not confirmed on the laptop yet |
|---|---|
| Office, Balanced, Turbo and fan boost | battery protection modes |
| custom power limits and a custom fan curve | effect of the delay between fan speed steps |
| CPU temperature limit | GPU offsets |
| showing and hiding the BIOS menu | |
| built-in keyboard lighting, K552, Logitech G502 | |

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

1. The mode button belongs to the service while it runs. When the service stops
   normally the button goes back to the firmware, unless a custom fan curve is in
   use: the EC only follows one while it believes a Control Center is running.
2. The other switches of the vendor app (webcam, USB, touchpad, Fn lock, idle
   timer) are not offered.
3. On a locked-down kernel `acpi_call` cannot load, so nothing can be written to
   the EC. Restart into a normal kernel.

---

## Installation

```bash
# Arch build dependencies
sudo pacman -S --needed base-devel pkgconf libusb hidapi libxkbcommon libxcb libxkbcommon-x11

git clone https://github.com/Aineasg/Tongfang-control-centre.git
cd Tongfang-control-centre
cargo build --workspace --release
```

It needs Rust 1.100 or newer.

Load the kernel modules:

```bash
sudo modprobe acpi_call
sudo modprobe ec_sys write_support=1
```

Then follow **`system/README.md`**. It installs the module autoload, the
**critical** `hid-ite8291r3` blacklist (it prevents a boot freeze on this
chassis), the udev rule, and the service that lets your user (through the
`hwctl` group) reach the EC without `sudo`.

Check the readings first; `status` changes nothing:

```bash
cargo run --release -- status
```

Then install the service. It writes to the EC as soon as it starts, and the window
and the commands need it:

```bash
system/install-service.sh
```

This puts the program in `~/.local/bin`. Run `control-center` to open the window.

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
| `system/README.md` | system install and what the service does |
| `CHANGELOG.md` | what changed and why |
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
