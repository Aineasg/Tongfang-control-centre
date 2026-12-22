# Changelog

## 2026-12-23 — Security updates of the libraries

**Why:** RUSTSEC-2026-0459 (the SQLite binding). The program uses the system's
SQLite, which is current; the binding is now too, and the lock file has no known
advisory left.

- rusqlite 0.37 -> 0.44, libsqlite3-sys 0.41, and newer libc, rustix and tokio.

## 2026-12-21 — The window no longer freezes while hidden

**Why:** Hyprland said "Application Not Responding". Drawing waited for the
desktop's next frame, which a hidden window does not get, and the service asks for
a redraw every second. Reproduced: no answer for 7.5 s while hidden; now 8 ms.

- vsync is off and the redraw itself waits for the desktop's frame, so a hidden
  window draws once and sleeps. `idle_loop.rs`, `app_frame.rs`.
- New `tools/pretend_desktop.py`: a desktop without a screen that hides the window
  and checks that it still answers (`PREVIEW_STAY` in `examples/preview.rs`).

## 2026-12-21 — A custom profile at 100% runs the fans at their true maximum

**Why:** the EC's 100% curve is slower than fan boost, which the slider's
100% uses; a custom profile switched boost off.

- A profile whose curve is 100% at every temperature, for both fans, ends its write
  with the recorded boost writes (3 more). Another mode or a lower slider ends boost.
- The curve editor says so. Changed: `ec-hal/src/{command,fan_table,sequence,remembered}.rs`,
  `pages/custom_curves.rs`; tests in `ec-hal/tests/boost_state.rs`.

## 2026-12-21 — A mode change reacts at once

**Why:** the popup and system profile waited for polls (0.3-1.2 s after
the write in the log), and GPU offsets held the next press back about 2.2 s.

- The popup and system profile follow the choice itself, just before the EC write;
  a failed write puts the profile back and the mode in force is shown again.
- GPU offsets are set on their own thread. LACT's 2 s confirmation is unchanged. A
  failure is now a notification, no longer the answer to the command.
- A second quick press goes on from the mode just written: the EC reports the old
  limits for up to a second. A press no longer runs `sensors` (60 ms).
- EC writes, their order and their pauses are unchanged.
- New: `news.rs`, `service/{mode_change,gpu_worker,custom_profile}.rs`,
  `sync/{awaited,in_force}.rs`. Changed: `service/{ec_worker,mode_button,mod,server}.rs`,
  `sync/{mod,syncer,ec_watch,profiles_daemon}.rs`, `notice.rs`, `messages.rs`,
  `app_frame.rs`, `commands/describe.rs` ("Balanced").

## 2026-12-20 — The middle mode is shown as "Balanced"

**Why:** "Gaming" is the vendor's name; "Balanced" says what the mode does.

- New `ReadyMode::label()` is what screens show; `name()` stays "Gaming" because saved
  profiles, the mode button and the EC sensors match on it.
- Changed: `ec-hal/src/command.rs`, `pages/performance.rs`, `app_frame.rs`,
  `service/ec_worker.rs`, `service/mode_button.rs`, `notice.rs`.

## 2026-12-20 — Every power mode change is announced, custom profiles by name

**Why:** only the chassis button showed anything, and custom mode
looked like Balanced.

- The sync thread says what is in force whenever it changes: a banner through the
  desktop shell and `noctalia msg osd-show`. It covers the window, the card, the
  command line, the button, battery saver and a profile picked in Noctalia.
- Custom mode no longer pushes `balanced` into power-profiles-daemon when its
  limits look like Gaming's.
- A profile picked elsewhere is now seen at once (`gdbus monitor`), not after 5 s.
- Files: `control-center` (`notice.rs`, `popup.rs`, `sync/`, `service/`),
  `ec-hal` (`control.rs`, `remembered.rs`).

## 2026-12-20 — No writes on an untested laptop model

**Why:** the register values were
recorded on one model and may mean something else on another.

- On a model not in `TESTED_MODELS` (or with an unreadable name) nothing goes
  through `acpi_call`, the BIOS overclocking menu switch is refused, the mode
  button is left to the firmware, and `status` says why. Keyboard and mouse
  lighting keep working.
- **Add a model:** after comparing its vendor Control Center values, add the name
  from `/sys/class/dmi/id/product_name` in `crates/app-config/src/model.rs`.
- Files: `app-config/model.rs`, `ec-hal` (`model.rs`, `acpi.rs`, `error.rs`),
  `app-core/bios.rs`, `control-center` (`service/hotkeys.rs`, `commands/status.rs`).

## 2026-12-20 — One program: a service, with the window and commands as clients

**Why:** the app should behave like the vendor's: always running,
with the window and the desktop shell as two views of it.

- **One binary**, `control-center`: the window, `daemon`, `status`, `watch`,
  `describe`, `events` and the commands. It replaces `control-center-cli` and
  `power_profile_sync`.
- **One service**, `control-center.service`, is the only thing that drives the
  hardware. Keyboard animations carry on with the window closed; the mode button
  and light keys show a notification. Install: `system/install-service.sh`.
- **One database**, `data/control-center.db`, for every saved setting, with each
  save kept. Older files are imported once and left in place.
- **Smaller:** the `glow` renderer. Clean release build 35 s to 25 s, `target/`
  1.2 GB to 688 MB, programs 27.6 MB (three) to 11.4 MB.

**Files:** new `crates/store`, `crates/control-center` (from `gui`, `cli`,
`profile-sync`); `app-core`, `ec-hal`, `kbd-hal`, `battery-hal`, `profiles`,
`gpu-hal`; `system/`; `tools/ec-try`.

## 2026-12-20 — Fixes from three code reviews

**Why:** findings of a review of the whole source.

- **Battery saver:** Restore no longer writes the unplug service's values back
  on mains, or switches off cores it never switched. Core types come from the
  kernel, not clock speeds. A restore where every write fails says so.
- **Unplug service:** a killed run is undone by the next one; power-saver is
  left when AC returns; no kernel-log button fallback while it holds the button.
- **GPU:** no NVML session is kept, so it cannot hold the card awake. Your own
  LACT offsets can be put back even outside the sliders' range.
- **Window:** unapplied Custom edits survive other writes; the Custom card applies
  the profile selected on disk; a failed mode read is retried; the log file is
  written without a terminal; renames of two profiles both stick.
- **Keyboard and peripherals:** a dropped USB keyboard is reopened; K552 and
  G502 colour effects use the chosen colour; low K552 brightness stays low; old
  colour-only profiles load.
- **EC:** reading the factory tables puts the live table and app bit back.
- **System files:** hidraw rules name the exact device; EC window is read-only;
  debugfs root cannot be listed; a missing `acpi_call` no longer skips the rest.
- **ec-try:** undo keeps the fan table switch; `factory` can be undone; mode
  recipes end boost and give the button back, as the app does.

**Files:** `battery-hal` (new `originals.rs`), `profile-sync`, `app-config`
(`battery.rs`), `app-core`, `gpu-hal`, `gui`, `kbd-hal`, `rgb-devices`,
`profiles`, `ec-hal` (`factory.rs`), `system/`, `tools/ec-try`.

## 2026-12-19 — The session service skips itself where there is no EC

**Why:** on a machine or kernel without the EC file (a VM, the EAC kernel) the
program exits 1 and `Restart=on-failure` retried it every 5 s forever; seen in
a virtual machine. The unit now has a `/proc/acpi/call`
condition, and its session wait became an `ExecCondition`
that also needs `ec0/io` readable, so it is skipped, not failed.

**Files:** `system/systemd/control-center-power-profile-sync.service`.

## 2026-12-19 — The mode button reaches a saved profile

**Why:** Office, Gaming, Turbo, then the saved profile "Gaming" on
mains or "Battery_Mode" on battery, then Office. To do that the session service
keeps the button (bit 0 of `0x0741`) while it runs, and mode changes leave it
set. A normal stop hands it back, unless a custom curve is in use.

**Files:** `ec-hal` (`control.rs`), `profile-sync` (new `mode_button.rs`,
`hotkeys.rs`), `app-config` (`limits.rs`).

## 2026-12-19 — The mode button leaves custom mode

**Why:** in custom mode, or with a fan speed held, the controller only reports
the button (`0xB0`) and leaves switching to software. The session service now
switches: from custom to Office, from a held fan speed to the next mode.

**Files:** `ec-hal` (`hotkeys.rs`), `profile-sync` (`hotkeys.rs`), `gui`.

## 2026-12-19 — The keyboard light keys work again

**Why:** the keys reach Linux only as a firmware event (`0xB1` down, `0xB2` up)
that nothing acted on. The app handles them while open, the session service
while it is closed. Five stops: 0, 12, 25, 37, 50.

**Files:** `ec-hal` (new `hotkeys.rs`, `hotkeys_socket.rs`), `kbd-hal`, `gui`
(new `light_keys.rs`), `profile-sync` (new `hotkeys.rs`), `app-config`.

## 2026-12-19 — EC pause lowered from 6 ms to 1 ms

**Why:** 1 ms was tried and gives faster fan and mode changes.
The vendor uses up to 6 ms.

**Files:** `app-config` (`limits.rs`).

## 2026-12-19 — A shell can apply a saved custom profile

**What:** `control-center-cli status` lists the saved profiles;
`profile custom N` applies one, as the window's Apply does.

**Files:** `cli` (`main.rs`, `status.rs`), `app-core` (`custom_store.rs`, `ec.rs`).

## 2026-12-19 — The battery service keeps a lower frequency cap

**Why:** it wrote its 2.1 GHz back over the Battery saver's 1.2 GHz.

**Files:** `profile-sync` (`cpu.rs`).

## 2026-12-19 — Battery saver trimmed; deeper Aggressive preset

**What:** TLP and powertop removed (not installed). Settings the user may not
write are greyed out; the permissions service now grants them. Aggressive is
1.2 GHz, 4 E-cores, 15 W. The page says what unplugging already does and what
keeps the NVIDIA card awake. Off cores are no longer counted as failures.

**Files:** `battery-hal` (new `access.rs`, `nvidia.rs`), `app-config`
(new `battery.rs`), `profile-sync` (`cpu.rs`), `gui` (`pages/battery.rs`,
`app.rs`), the permissions service, `docs/BATTERY_OPTIMIZER.md`.

## 2026-12-19 — Battery saver: no forced NVIDIA power-off; Restore fixed

**Why:** the power-off sent a firmware call to the NVIDIA card's connection while
its driver was loaded. The driver's own sleep (RTD3) is already on. Settings the
app was not allowed to write were still remembered, so Restore failed on them.

**Files:** `battery-hal` (`steps.rs`, `steps/cpu.rs`, `lib.rs`, `config.rs`,
`Cargo.toml`, `saved_state.rs`: values saved before a reboot are ignored), `gui`
(`pages/battery.rs`).

## 2026-12-19 — Picking a colour colours the keys at once

**What:** the "Colour all keys" button is gone: in Paint mode a new colour fills
the keyboard (untick "A new colour fills all keys" to paint several colours); in
Select mode it colours the selection.

**Files:** `gui` (`pages/keyboard.rs`, `pages/keyboard_grid.rs`,
`command_queue.rs`, `worker_commands.rs`).

## 2026-12-19 — On-screen effects follow the clock; no dark pause

**Why:** the screen counted frames and held a second of dark between breaths, so
it fell behind the keyboard.

**Files:** `app-core` (`live_view.rs`), `kbd-hal` (`anim.rs`).

## 2026-12-19 — On-screen breathing fades to black, as the keyboard does

**Files:** `kbd-hal` (`anim.rs`), `app-core` (`live_view.rs`).

## 2026-12-19 — The screen knows the effects' colours

**What:** before the first effect the app sends the official app's seven palette
colours (about a second); on-screen breathing goes through them in slot order.
The order and timing on the keyboard are not confirmed.

**Files:** `app-config` (`rgb.rs`), `kbd-hal` (`startup.rs`, `controller.rs`,
`anim.rs`), `app-core` (`keyboard.rs`, `live_view.rs`).

## 2026-12-19 — Effect speed the right way round; livelier fire

**What:** speed 1 is now the slowest on the keyboard (the earlier "fix" from the
driver's notes had reversed it). Fire has tongues of different heights that reach
the function row, and no white flashes. The fan switch control says it is a delay.

**Files:** `kbd-hal` (`protocol.rs`, `startup.rs`, `anim.rs`, `lib.rs`), `gui`
(`pages/custom_limits.rs`).

## 2026-12-19 — The on-screen wave travels right, like the keyboard's

**Files:** `kbd-hal` (`anim.rs`), `app-core` (`live_view.rs`).

## 2026-12-19 — The on-screen keyboard shows what is lit; one start-up button

**What:** app animations are mirrored frame by frame. Wave, rainbow, breathing
and aurora run by the chip are imitated (it cannot be read back); the others are
named. "Save as start-up" replaces the two save buttons.

**Files:** `app-core` (`live_view.rs`, `keyboard.rs`, `lib.rs`), `gui`
(`worker.rs`, `worker_commands.rs`, `messages.rs`, `pages/keyboard*.rs`).

## 2026-12-19 — Keep an effect after shutdown; react to key presses

**Why:** the official app saves effects as start-up (three USB captures).

**What:** a button saves the running effect. "React to my key presses" for
reactive, ripple, aurora and spark. Effects now send what the official app sends:
your brightness (was fixed at half) and palette colour 8. The failed per-key
save test is removed. Only wave, breathing and reactive were recorded as
start-up; the other six use the same bytes around their recorded effect ids.

**Files:** `kbd-hal` (`startup.rs`, `protocol.rs`, `controller.rs`), `app-config`
(`rgb.rs`), `app-core`, `cli`, `gui` (`pages/keyboard_effects.rs`).

## 2026-12-19 — Result: the save flag keeps the mode, not the key colours

Owner ran a test sending per-key mode (51) with the save flag, set a plain colour, shut down fully: the keyboard
booted dark. Saving a start-up colour in the app puts it back. Do not offer the
flag as a way to keep a layout.

## 2026-12-19 — Say that only one colour is kept after shutdown

**Why:** the button read as if it kept the painted layout.

**Files:** `gui` (`pages/keyboard.rs`, `worker_commands.rs`).

## 2026-12-19 — Smoother animations; several colours in Select mode

**Why:** slow speeds lowered the frame rate (fire at 7 a second) and frames used
51 of 256 colour levels. Coloured keys stayed selected, so the next colour
repainted them and the keyboard ended up one colour.

**What:** animations draw 30 frames a second in full colour and speed changes the
step; fire blends between steps. After a selection is coloured, picking keys
starts a new selection.

**Files:** `kbd-hal` (`anim.rs`, `controller.rs`), `app-core` (`keyboard.rs`),
`gui` (`pages/keyboard.rs`, `pages/keyboard_grid.rs`).

## 2026-12-19 — Keys change as you paint

**Why:** a second window could not open the keyboard (the first one held it) and
said nothing. A fast drag skipped keys, and every painted key queued a write.

**What:** painted keys change on screen at once; queued writes are joined; the
whole line of a drag is painted; a new colour reaches selected keys and a running
animation without a button; brightness follows while dragging. A keyboard held by
another program is reported on the page and picked up once it is free.

**Files:** `gui` (`command_queue.rs`, `keyboard_stroke.rs`, `pages/keyboard*.rs`,
`worker.rs`, `worker_commands.rs`, `messages.rs`), `kbd-hal` (`controller.rs`),
`app-core` (`keyboard.rs`).

## 2026-12-19 — What the Windows app had and this one did not

**What:**
* Custom mode: five named profiles; CPU temperature limit (EC 0x0786, default the
  vendor's 95 °C) and fan switch speed (0x0787), both as the vendor service was
  recorded writing them. Apply is above the settings.
* GPU: Turbo "OC ON" and optional offsets per profile, through LACT. Leaving puts
  your own offsets back.
* Keyboard: click or drag to paint keys (right button switches off), Select mode,
  colour picker, backlight switch, scroll wheel on the sliders, the vendor's nine
  effects by its names (`random` is now `reactive`, `fireworks` is `spark`).
* Fixed: the effect speed slider ran backwards (the chip's 0 is fastest).
* Battery: protection moved here from Performance, with the Windows names; the
  saver's buttons are on top.

**Not tried on hardware:** everything above.

**Files:** `app-config` (`gpu.rs`, `limits.rs`, `ec_map.rs`), `ec-hal`, `app-core`
(`custom_store.rs`, `gpu_overclock.rs`, `ec.rs`), `gpu-hal` (`lact.rs`),
`kbd-hal` (`protocol.rs`), `gui`, `cli`, `tools/fake-ec`.

## 2026-12-19 — Name the locked-down kernel

**What:** on `cachyos-eac` the card advised `modprobe`, which that kernel refuses.
It now says to restart into the normal kernel.

**Files:** `cli` (`status.rs`), `ec-hal` (`error.rs`).

## 2026-12-19 — Keep a keyboard colour after shutdown

**What:** a button on the Keyboard page stores one colour in the keyboard itself,
sending exactly the 16 commands the official Windows app sends (captured with
USBPcap). The official app stores no per-key colours, so neither does this.

**Files:** `kbd-hal` (`startup.rs`, `controller.rs`), `app-config` (`rgb.rs`),
`app-core` (`keyboard.rs`), `gui` (`messages.rs`, `worker_commands.rs`,
`pages/keyboard.rs`).

## 2026-12-19 — Quiet in the background; EC viewer removed

**Why:** the system felt slow. A hidden window burned a whole CPU core, and every
second the app read the whole EC window twice (about 220 ms of kernel waiting).

**What:** the EC viewer is gone. Only the six bytes shown are read (3 ms), nothing
is polled while the window is hidden, the hidden window sleeps, a sleeping dGPU
is not woken, and the power-button service checks 4 times a second, not 25.

**Files:** `ec-hal` (`sensors.rs`, `lib.rs`), `gui` (`worker.rs`, `draw_watch.rs`,
`idle_loop.rs`, `app.rs`, `messages.rs`, `pages/`, `main.rs`, `Cargo.toml`: `winit`,
already part of eframe), `gpu-hal`, `profile-sync`.

## 2026-12-19 — The fan slider works in custom mode

**What:** it refused every position between Auto and Max there, though the slider
itself runs on custom mode. Now a speed raises your own saved curve and keeps
your limits; Auto writes your custom mode back.

**Files:** `ec-hal` (`fan_speed.rs`, `command.rs`, `sequence.rs`, `floor_move.rs`,
`remembered.rs`, `control.rs`), `gui` (`fan_slider.rs`, `ec_worker.rs`,
`ec_queue.rs`), `cli`.

## 2026-12-19 — Faster fans, controls that do not lock, Custom card, BIOS page

**What:**
- A slider speed also sets the vendor's "fan switch speed" to 100 ms (`0x0787`),
  so the fans move to it quickly. Auto restores the EC's own.
- Moving the slider again rewrites only the fan speeds (about 35 writes, not 215).
- The window no longer locks while writing: the newest request wins and shows at
  once; progress sits in the status bar; the dials glide.
- A Custom card after Turbo, and `control-center-cli profile custom`.
- A BIOS page: show or hide the CPU Advanced Performance Menu (through a
  root-owned copy of `tools/oc_menu.py` and `pkexec`), and view the memory
  overclock, voltage offset and power-on-with-charger settings.

**Not verified on hardware:** the switch speed's effect and the short slider write.

**Files:** `ec-hal` (new `floor_move.rs`, `remembered.rs`), `app-config` (new
`bios_map.rs`), `app-core` (new `bios.rs`), `cli`, `gui` (new `ec_queue.rs`,
`pages/bios.rs`), `tools/oc_menu.py`.

## 2026-12-19 — The slider's middle positions now use custom mode

**What:** on the laptop, a raised curve written in a ready mode did nothing (only
Auto and Max worked). The one written curve that ever moved the fans was in
custom mode, so a slider speed is now written as custom mode, with that mode's
power limits and its factory curve raised. The app still shows the mode it came
from; Auto writes that mode again. PL4 cannot be read in a ready mode: Office and
Gaming use the vendor's custom default (100 W), Turbo 145 W.

**Not verified on hardware.**

**Files:** `ec-hal` (`sequence.rs`, `command.rs`, `control.rs`, `tests/fan_speed.rs`),
`app-config/limits.rs`, `cli/status.rs`.

## 2026-12-19 — A fan speed slider; the window follows the mode button

**What:** "Auto/Boost" is now one slider. In between, the current mode is written
again with its factory fan curve raised to at least that speed, so the fans are
never slower than the vendor's curve. Custom mode keeps its own curve. While a
speed is set the mode button is paused, because the EC only follows a changed
curve for an app. The window now takes the active mode from the live power
limits: the button changes those, not the register it was read from.

**Not verified on hardware:** that the EC follows the raised curve in a ready mode.

**Files:** `ec-hal` (new `fan_speed.rs`; `fan_table.rs`, `command.rs`,
`sequence.rs`, `control.rs`, `state.rs`, `sensors.rs`, tests), `cli`, `gui`
(new `pages/fan_slider.rs`; `performance.rs`, `app_frame.rs`, `ec_worker.rs`).

## 2026-12-19 — Mode changes in a second, the mode button back, boost can be stopped

**Why:** three faults found on the first real run.
- A change took 45 s: writes went through `\_SB.AMW0.WMBC` (60 ms of firmware
  sleep each) plus a 300 ms pause of ours. They now go through `\_SB.INOU`
  (`ECRR`, and `MMRW` for writes), the EC's RAM as the Windows driver and the
  kernel's `uniwill-laptop` use it, with the vendor's 6 ms pause.
- The mode button stopped working: bit 0 of `0x0741` was set and never cleared,
  which leaves the button to software. Ready modes now clear it; custom keeps it.
- Fan boost could not be switched off from the window: it was a tick box drawn
  from a read-back. Now "Auto" and "Boost" buttons, and choosing a mode ends boost.

**Files:** `ec-hal` (`mailbox.rs`, `acpi.rs`, `sequence.rs`, `control.rs`,
`factory.rs`, tests), `app-config` (`ec_map.rs`, `limits.rs`), `app-core/ec.rs`,
`gui/pages/performance.rs`, README, ARCHITECTURE.

## 2026-12-19 — The vendor's own EC writes, a new window, a code cleanup

**What:** modes, fan boost, custom mode (power limits and fan curve) and battery
protection now send exactly the writes recorded from the Windows Control Center.
"Balanced" is now "Gaming", the vendor's name. New window: Performance, Custom,
Keyboard, Battery saver, Devices, EC viewer, with progress while writing.
Rust 1.100.1, edition 2024, updated crates (`cargo audit`: 7 vulnerabilities
before, 0 after; 4 "unmaintained" notices remain through `eframe`).

**Removed, as guesses rather than vendor behaviour:** tau, the `0x072B` fan
curve, the `0x07B9` charge limit, the cTGP offset, the `0x09EF` flag, the fan
watchdog and its units, the `power-hal` crate, unused colour tables.

**Why:** the old writes came from probing; the recording is what the vendor does.

**Cleanup:** the EC layer is separate steps that can be tested without hardware;
the window, sync service and drivers are split into small files; the EC has its
own thread so readings stay live during a write.

**Checked:** `cargo test --workspace`, clippy clean, all 550 writes of
office/gaming/turbo/boost/custom identical to `tools/ec-try` from the same start.
Window drawn offscreen with made-up readings. **Not tried on hardware:** this
app's own binaries, and battery protection in any form.

**Files:** `crates/*`, `system/`, `tools/ec-try`, docs.

## 2026-12-19 — Power profile no longer jumps when a tool talks to the EC

**What:** the profile sync service decides from the live power limits only
(EC `0x046A/0x046B`). It no longer reads `0x048D` as a mode byte.

**Why:** `0x048D` is the EC mailbox's data register, so it holds whatever the
last EC call carried. Running `ec-try` flipped the profile every few seconds.

**Tried on hardware:** `ec-try run office` under load, then `undo`: one profile
change each way; fans automatic at 38% (about 2400 RPM), then restored.

**Files:** `crates/ec-hal/examples/power_profile_sync.rs`; also
`tools/ec-try/{ec_try,test_ec_try}.py` (the hint after a stop works from any folder).

## 2026-12-19 (night) — Official fan curve and mode writes; a tool to try them

**What:** `tools/fake-ec/` now restarts the vendor service per case, keeps its
saved fan tables, and records every Fan/Control button. `tools/ec-try/` tries
one recorded change on the real EC and puts it back (not yet run
against the hardware).

**Why:** the recording gives the vendor's exact bytes for modes, fan boost,
power limits, the fan curve and battery modes.

**Files:** `tools/fake-ec/{record,service,commands,export_sequences}.py`,
`driver.c`, `tools/ec-try/{ec_try,ec_access,recipes,factory,test_ec_try}.py`,
`tools/ec-try/recorded.json`.

**Tried on hardware:** fan boost, office, turbo and gaming work on the real EC.
A bare experiment name now prints the `run` command instead of the whole help.
The fan curve wrote cleanly but had no effect: `curve` and `power` now set
`0x0741` bit 0 first, as the service does. New read-only `fans` command.
Tests on hardware: the curve runs the fans at 50%; custom limits held 55 W then 45 W.
The fake EC now serves factory tables when the service asks for them, and
`ec-try` replays the recorded writes in order (new `factory` command reads the
EC's own tables; modes now load and switch on their table, as the app does).

## 2026-12-19 — Fake EC to record what the vendor service writes

**What:** `tools/fake-ec/` runs the vendor's `GCUService.exe` under Wine in a
sandbox with no hardware, network or home folder, against a pretend EC that
logs every write.

**Why:** the vendor's write code is encrypted; this shows exactly what it sends.

**Files:** `tools/fake-ec/*` (`box.sh` sandbox, `driver.c` fake EC, `hook.cs`
WMI redirect, `fake_uefi.c` firmware variables, `record.py` the button presses).

## 2026-12-19 — Profile limits taken from the vendor Control Center

**What:** PL4 and TCC offset for turbo/office/balanced, and all of custom, now
match the vendor's `UserPofiles/Mode*_Profile1.json`. Office and balanced TCC
were swapped; turbo PL4 was 175 W instead of 145 W.

**Why:** the vendor files are the reference. Gaming and office also match the
factory default registers in this laptop's EC dump.

**Files:** `crates/app-config/src/fan.rs`.

## 2026-12-19 — BIOS menu toggle and a Windows recorder

**What:** `tools/oc_menu.py` shows or hides "CPU Advanced Performance Menu" in
BIOS setup (one byte of a UEFI variable, backed up first). `tools/windows-recorder/`
notes what each vendor Control Center feature changes; it only reads.

**Why:** the vendor's own write code is encrypted, so watching its effects is
how the remaining features get ported.

**Status:** `off` and `on` both confirmed on this laptop: the menu disappeared
from BIOS setup, came back, and kept the settings made in it. The recorder has never been run.

**Files:** `tools/oc_menu.py`, `tools/test_oc_menu.py`, `tools/windows-recorder/*`.

## 2026-12-19 — fan RPM read from the right bytes

**What:** fan speeds now come from EC window offsets `0x64/0x65` and `0x6C/0x6D`
(were `0x08/0x09` and `0xC8/0xC9`, which are not tachometers). The GPU fan shows
RPM even with the dGPU off. The "fan level" and "fan duty" readings are gone:
they were the high byte of the GPU fan RPM and EC `0x460` (`FFAN` in the DSDT,
a 4-bit field of unknown meaning). In
`control-center-cli status`, `fan.level` is replaced by `fan.cpu_rpm` and
`fan.gpu_rpm`. Comments and README corrected: `0x6A/0x6B` are PL1/PL2 watts.
No EC write changed.

**Why:** the board's DSDT, a saved EC dump and the vendor Control Center's
register map agree on these addresses.

**Files:** `crates/app-config/src/fan.rs`, `crates/ec-hal/src/lib.rs`,
`crates/cli/src/main.rs`, `crates/gui/src/main.rs`,
`crates/app-core/examples/status.rs`, `README.md`.
