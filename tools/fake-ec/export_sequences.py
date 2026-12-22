"""Turn a recording into the write sequences that tools/ec-try replays.

Usage: python3 -I export_sequences.py <report.txt> <recorded.json>
"""

import json
import re
import sys

WRITE = re.compile(r"W 0x([0-9A-F]{4}) = 0x([0-9A-F]{2}) ")
# Action name -> (group, step) as they are titled in the report.
ACTIONS = {
    "office": ("OFFICE mode", "OFFICE mode"),
    "turbo": ("TURBO mode", "TURBO mode"),
    "custom": ("custom fan curves", "enter CUSTOM mode"),
    "boost": ("OFFICE mode", "fan boost on"),
}
# The app's start applies gaming: everything from here on, after its handshake.
APP_PRESENT = (0x0741, 0x81)


def sections(lines) -> dict:
    """(group, step) -> the (address, value) writes under that heading."""
    result, group, step = {}, "", ""
    for line in lines:
        if line.startswith("######## "):
            group = line[9:].strip()
        elif line.startswith("=== "):
            step = line[4:].split(" (")[0].strip()
        match = WRITE.match(line)
        if match:
            write = (int(match[1], 16), int(match[2], 16))
            result.setdefault((group, step), []).append(write)
    return result


def export(lines) -> dict:
    found = sections(lines)
    actions = {name: found[key] for name, key in ACTIONS.items()}
    start = found[("OFFICE mode", "service start")]
    actions["gaming"] = start[start.index(APP_PRESENT):]
    return actions


def main():
    with open(sys.argv[1]) as handle:
        actions = export(handle)
    with open(sys.argv[2], "w") as handle:
        json.dump(actions, handle, separators=(",", ":"))


if __name__ == "__main__":
    main()
