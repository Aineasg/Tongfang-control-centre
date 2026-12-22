# Development notes

## What this is

A native Linux control centre for **one specific laptop**: a Tongfang/AiStone
**X6RP57TW** (Uniwill PH6PRxx barebones) — i9-14900HX, RTX 5070 Ti, ITE
IT5570E EC, ITE 8291 RGB keyboard. Rust workspace, ported from an earlier
Python/GTK4 project.

Every EC address in here is calibrated to this one machine. Addresses from the
mainline kernel `uniwill-laptop` driver target a *different* Uniwill chassis
variant and **do not work here** — do not "correct" `app-config` against them.

## Commands

```bash
cargo build --workspace --release
cargo test --workspace                       # nothing here touches hardware
cargo clippy --workspace --all-targets       # kept clean
cargo run --release                   # the app
cargo run --release -- status                # read-only check
cargo run -p ec-hal --example ec_snapshot    # dump the 256-byte EC window
cargo run -p ec-hal --example ec_diff -- A B # compare two dumps
cargo run -p control-center --example preview -- Performance shot.ppm  # made-up readings
(cd tools/ec-try && python3 -B -m unittest)  # the hardware trial tool
(cd tools/fake-ec && python3 -B -m unittest) # the pretend EC
```

Rust 1.100 or newer (edition 2024). Build deps (Arch): `base-devel pkgconf
libusb hidapi libxkbcommon libxcb libxkbcommon-x11`.

## Code rules

One file, one job; keep files near 300 lines and functions near 40. EC bytes come
from the vendor recording, never from guesses. EC addresses and limits live in
`app-config`. Update `ARCHITECTURE.md` and `CHANGELOG.md` with each change.
