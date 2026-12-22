# system/

Boot-time config, mirroring `/etc`. Nothing installs automatically — copy
what you want.

## `ec_sys module not loaded` after you already modprobe'd it?

The module is loaded. `/sys/kernel/debug` is root-only-traversable, so a
non-root process can't confirm `ec0/io` exists — and Rust's `Path::exists()`
reports "permission denied" as `false`. Fix the permissions (the service hands
the hardware files to an `hwctl` group, mode 0660):

```bash
sudo groupadd -r hwctl && sudo usermod -aG hwctl "$USER"   # then reboot (with lingering on, logging out is not enough)
sudo cp system/systemd/control-center-hw-perms.service /etc/systemd/system/
sudo systemctl daemon-reload
sudo systemctl enable --now control-center-hw-perms.service

ls -l /proc/acpi/call /sys/kernel/debug/ec/ec0/io   # both root:hwctl; rw-rw---- and rw-r-----
cargo run --release -- status                       # works without sudo now
```

## Untested laptop models
The controller and firmware are only written on models listed in
`crates/app-config/src/model.rs`. Anywhere else the app reads and lights the
keyboard, nothing more. `tools/ec-try` does not check; do not run it there.

## Full install

```bash
# Autoload the kernel modules at boot
sudo cp system/modules-load.d/control-center.conf /etc/modules-load.d/
sudo cp system/modprobe.d/ec_sys.conf /etc/modprobe.d/

# CRITICAL on this chassis — prevents a boot freeze (see file comments)
sudo cp system/modprobe.d/hid-ite8291r3-blacklist.conf /etc/modprobe.d/

# Non-root device + EC access. The group gets the hardware files.
sudo groupadd -rf hwctl && sudo usermod -aG hwctl "$USER"
sudo install -m644 system/udev/70-control-center.rules /etc/udev/rules.d/
sudo cp system/systemd/control-center-hw-perms.service /etc/systemd/system/
sudo udevadm control --reload-rules && sudo udevadm trigger
sudo systemctl daemon-reload
sudo systemctl enable --now control-center-hw-perms.service

sudo reboot   # applies the group and confirms the modprobe.d changes stick
```

**Already had `hw-perms` installed?** Re-copy and restart it — it now also
covers `intel-rapl` (PL1), and each core's `scaling_max_freq` and `online`
(battery-mode's frequency cap and core offlining):

```bash
sudo cp system/systemd/control-center-hw-perms.service /etc/systemd/system/
sudo systemctl daemon-reload
sudo systemctl restart control-center-hw-perms.service
ls -l /sys/devices/system/cpu/cpu2/online   # should be -rw-rw---- root hwctl
```

## The old fan watchdog

Removed: the fan curve it guarded against is gone. If you installed it:

```bash
sudo systemctl disable --now control-center-fan-watchdog.timer
sudo rm /etc/systemd/system/control-center-fan-watchdog.{service,timer} /usr/local/sbin/fan_watchdog
sudo systemctl daemon-reload
```

## The service

`control-center daemon` is the one program that changes the hardware; the
window and the commands ask it. While it runs it:

- follows the EC's mode with the system power profile (Office → power-saver,
  Gaming → balanced, Turbo → performance), adopting a profile picked elsewhere;
- on battery caps the CPU to 2.1GHz, takes most cores offline, drops the panel
  to 60Hz, sets PCIe ASPM to `powersave` and shortens the audio codec's idle
  timeout, all reverted on AC (needs the `hw-perms` service above);
- runs the mode button (Office, Gaming, Turbo, then your saved profile
  "Gaming" on mains or "Battery_Mode" on battery) and the keyboard light keys,
  with a notification for each (needs the `hwctl` group, `acpi_call` and the
  udev rule);
- keeps keyboard animations going with the window closed.

Install or update it, without `sudo`:

```bash
system/install-service.sh
journalctl --user -u control-center -f   # watch it
```

It replaces `control-center-power-profile-sync.service`, which the script turns
off. Your saved data is in `data/control-center.db` in this folder; it is filled
once from `~/.config/rgb-fan-controller/` and
`~/.local/state/control-center/factory_tables.json`, which are left as they are.

If the profile switch works but the 60Hz step doesn't, `hyprctl` can't reach
the compositor from the service. Check with `systemctl --user
show-environment | grep HYPRLAND_INSTANCE_SIGNATURE`; if missing, add to
`hyprland.conf`:

```
exec-once = dbus-update-activation-environment --systemd DISPLAY WAYLAND_DISPLAY XDG_CURRENT_DESKTOP HYPRLAND_INSTANCE_SIGNATURE
```

## Notes

- `70-control-center.rules` gives the keyboard, K552 and G502 to the logged-in
  user only (`uaccess`). It replaces the old `99-control-center.rules`, which
  made them world-writable; delete that file if you still have it.
- `hid-ite8291r3-blacklist.conf` is **critical** on this chassis (carried
  over from the original Python project's `INSTALL.md`) — install it even
  before building anything.
