# Architecture

One paragraph per module: what it does, what it uses, what uses it.
Dependencies point one way: window or command line, then logic, then hardware.

## app-config
Constants only: the official EC addresses and bits (`ec_map.rs`), the safety
limits and EC pacing (`limits.rs`), the GPU offset limits (`gpu.rs`), the
keyboard layout and RGB sizes.
Uses nothing. Used by every other crate.

## ec-hal
The only code that writes the EC. `recording.rs` loads the vendor app's recorded
writes (`data/vendor_writes.json`), `sequence.rs` turns a `Command` into a list
of steps without touching hardware, `apply.rs` carries them out and
`control.rs` wraps that with a lock and the factory fan tables (`factory.rs`,
`fan_table.rs`). `fan_speed.rs` turns a fan slider position into a command. `floor_move.rs` is the short write for moving a slider speed already set; `remembered.rs` notes in runtime files what was last asked (boost, slider floor, custom mode). `state.rs` reads the mode back, `sensors.rs` reads the
few read-only bytes that are shown. `mailbox.rs` reads and writes the EC's RAM through the
firmware's `INOU` methods, over `acpi.rs`. Uses
app-config. Used by app-core and control-center.
`model.rs` refuses every `acpi_call` on a laptop not listed in
`app-config`'s `model.rs`; app-core and control-center ask it too.

## app-core
What the window can ask for. `AppState` owns the keyboard, external RGB, GPU
and battery-saver handles; `EcDesk` owns the EC. `custom_store.rs` keeps five
named profiles, every save of each, in the database. `gpu_overclock.rs` sets
Turbo "OC ON" and a profile's GPU offsets after a mode was written, and keeps
what to put back there too. `live_view.rs` says what the on-screen
keyboard shows while an effect or saved colour replaces the key colours. Uses ec-hal and the hardware crates. Used by
control-center.

## control-center
The one program. `service/` (`control-center daemon`) is the only code that
drives the hardware: `worker.rs` runs lighting, battery saver and polling,
`ec_worker.rs` runs every EC call on its own thread, `mode_button.rs` and
`hotkeys.rs` act on the keys, `mode_change.rs` tells the power thread (`news.rs`) of a mode before
it is written and `custom_profile.rs` applies saved ones, `gpu_worker.rs` sets the GPU
offsets on its own thread because LACT needs seconds to confirm them, `popup.rs` notifies, `server.rs` answers the
socket. `sync/` makes the system power profile follow the EC's live power
limits and applies battery savings while unplugged; it never writes the EC. A mode
chosen here reaches it as `News`, so popup and profile do not wait for a poll;
`awaited.rs` ignores the old mode until the EC reports the new one.
`protocol.rs` and `messages.rs` are what goes over the socket.
The window is `app.rs`, `app_frame.rs` and `pages/`; `link.rs` is its
connection, and nothing is polled while it is hidden. `idle_loop.rs` keeps it
answering the desktop then; `tools/pretend_desktop.py` tests that. `commands/` are the words
a shell runs (`status` only reads; `describe` lists the controls; `watch`
streams the status). Uses app-core, ec-hal, gpu-hal, battery-hal, kbd-hal and
store. Used by its systemd unit and by desktop widgets.
`notice.rs` says which power mode is in force when it changes (banner and
Noctalia popup); `sync/` feeds it, `popup.rs` draws banners for it and the
keyboard light.

## store
All saved data in one SQLite file, `data/control-center.db`: named documents,
every changed save a new version. `schema.rs` moves the layout forward (snapshot
first), `import.rs` brings in the older files once. Uses rusqlite. Used by
ec-hal, kbd-hal, battery-hal, profiles, app-core, control-center and
tools/ec-try.

## battery-hal
The battery saver: reversible Linux settings (CPU, PCIe, NVMe). `access.rs` says
which this user may write; `nvidia.rs` reads whether the card sleeps. `steps.rs` and
`steps/` change things, `saved_state.rs` remembers the old values, `originals.rs`
keeps the unplug service's values from being taken for yours, `readings.rs`
only reads. Uses app-config. Used by app-core.

## kbd-hal
The built-in ITE 8291 keyboard: `protocol.rs` (bytes), `transport.rs` (USB),
`controller.rs` (colours and effects), `startup.rs` (the colour the keyboard keeps), `state.rs` (last lighting), `anim.rs`
(animations drawn by the service). Uses app-config and store. Used by app-core, control-center, profiles.

## rgb-devices
The Redragon K552 keyboard and Logitech G502 mouse over hidraw. Uses hidapi.
Used by app-core and profiles.

## gpu-hal
Reads GPU temperature and load (NVML, else `nvidia-smi`), keeping no NVML
session between readings. `lact.rs` is the only
code that changes the GPU: it asks the LACT service to set clock offsets. Uses
app-config. Used by app-core.

## profiles
Saves and loads lighting profiles for all three devices. Uses kbd-hal and
rgb-devices. Used by app-core.

## tools
`ec-try` tries one recorded change on the real EC and undoes it. `fake-ec` runs
the vendor service against a pretend EC to record its writes (`setup.sh` prepares
the run folder; `probe.cs` asks the service for its effect numbers). `oc_menu.py`
shows or hides the BIOS CPU overclocking menu. `windows-recorder` records on
Windows. ec-try reads the same recording as ec-hal.

**BIOS page** — `app-config/bios_map.rs` holds the firmware variable's offsets, `app-core/bios.rs` reads it and runs the root helper (`tools/oc_menu.py`, installed to `/usr/local/sbin/control-center-oc-menu`) with `pkexec`; `control-center/pages/bios.rs` shows it and runs the helper. Nothing else depends on these.

**EC queue** — `control-center/service/ec_queue.rs` drops waiting EC requests that a newer one replaces; only `ec_worker.rs` uses it.

**Hotkeys.** `ec-hal`'s `hotkeys.rs` listens for the ACPI event over
`hotkeys_socket.rs` (netlink) and reads which key with `_WED`.
`service/hotkeys.rs` passes the mode button to `mode_button.rs` (which also takes
the button from the controller and uses `app-core` to apply a profile) and the
keyboard light keys to the lighting thread; `kbd-hal` does the stepping.
