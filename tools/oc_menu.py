#!/usr/bin/python3 -I
"""Show or hide the "CPU Advanced Performance Menu" in BIOS setup.

The vendor Control Center keeps this switch in one byte of a UEFI variable
(confirmed on this laptop 2026-12-19: `off` hid the menu, `on` brought it back with its settings kept).
This changes that byte and nothing else, and saves a copy first.

    sudo python3 oc_menu.py status
    sudo python3 oc_menu.py off
    sudo python3 oc_menu.py on
    sudo python3 oc_menu.py restore <backup file>

Reboot and open BIOS setup to see the result.
"""

import subprocess
import sys
import time
from pathlib import Path

VARIABLE = Path(
    "/sys/firmware/efi/efivars/OemMagicVariable-9f33f85c-13ca-4fd1-9c4a-96217722c593"
)
BACKUP_FOLDER = Path("/var/lib/control-center/backups")

# efivarfs puts 4 bytes of attributes in front of the variable's own data.
ATTRIBUTE_LENGTH = 4
DATA_LENGTH = 180
# Offsets inside the data, from the vendor's NVRAM_STRUCT.
SUPPORT_OFFSET = 0x6E
SWITCH_OFFSET = 0x6F


class Refused(Exception):
    """Something is not as expected, so nothing was written."""


def read_variable(path: Path) -> bytes:
    """Return attributes plus data, refusing anything of an unexpected shape."""
    content = path.read_bytes()
    expected = ATTRIBUTE_LENGTH + DATA_LENGTH
    if len(content) != expected:
        raise Refused(f"{path} is {len(content)} bytes, expected {expected}")
    return content


def switch_state(content: bytes) -> int:
    """Return 0 (hidden) or 1 (shown), refusing a board without the menu."""
    supported = content[ATTRIBUTE_LENGTH + SUPPORT_OFFSET]
    switch = content[ATTRIBUTE_LENGTH + SWITCH_OFFSET]
    if supported != 1:
        raise Refused(f"the firmware does not offer this menu (support byte {supported})")
    if switch not in (0, 1):
        raise Refused(f"the switch byte is {switch}, expected 0 or 1")
    return switch


def write_variable(path: Path, content: bytes) -> None:
    """Replace the whole variable in ONE write, as efivarfs requires."""
    # The kernel marks variables immutable to stop accidental deletion.
    on_firmware = str(path).startswith("/sys/")
    if on_firmware:
        subprocess.run(["chattr", "-i", str(path)], check=True)
    try:
        with open(path, "r+b", buffering=0) as handle:
            written = handle.write(content)
        if written != len(content):
            raise Refused(f"only {written} of {len(content)} bytes were written")
    finally:
        if on_firmware:
            subprocess.run(["chattr", "+i", str(path)], check=True)
    if path.read_bytes() != content:
        raise Refused("the variable does not read back as written")


def save_backup(content: bytes, folder: Path) -> Path:
    folder.mkdir(parents=True, exist_ok=True)
    stamp = time.strftime("%Y%m%d-%H%M%S")
    backup = folder / f"OemMagicVariable-{stamp}-{time.time_ns() % 1_000_000}.bin"
    with open(backup, "xb") as handle:
        handle.write(content)
    return backup


def set_menu(path: Path, wanted: int, backup_folder: Path):
    """Set the switch to 0 or 1. Returns the backup path, or None if unchanged."""
    before = read_variable(path)
    if switch_state(before) == wanted:
        return None
    backup = save_backup(before, backup_folder)
    after = bytearray(before)
    after[ATTRIBUTE_LENGTH + SWITCH_OFFSET] = wanted
    write_variable(path, bytes(after))
    return backup


def restore(path: Path, backup: Path) -> None:
    content = read_variable(backup)
    read_variable(path)
    write_variable(path, content)


def main(arguments) -> int:
    try:
        if arguments == ["status"]:
            shown = switch_state(read_variable(VARIABLE))
            print("menu is shown" if shown else "menu is hidden")
        elif arguments in (["on"], ["off"]):
            backup = set_menu(VARIABLE, 1 if arguments == ["on"] else 0, BACKUP_FOLDER)
            if backup is None:
                print("already set, nothing written")
            else:
                print(f"done, reboot to see it. Backup: {backup}")
        elif len(arguments) == 2 and arguments[0] == "restore":
            restore(VARIABLE, Path(arguments[1]))
            print("restored, reboot to see it")
        else:
            print(__doc__)
            return 2
    except (Refused, OSError, subprocess.CalledProcessError) as error:
        print(f"error: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
