"""What each experiment writes: the vendor service's own writes, replayed."""

import json
from dataclasses import dataclass
from pathlib import Path

# Made by tools/fake-ec/export_sequences.py from a recording of the service.
# The app replays the same file, so there is one copy of the recording.
RECORDED_FILE = Path(__file__).parents[2] / "crates/ec-hal/data/vendor_writes.json"
FAN_TABLE = range(0x0F00, 0x0F60)
CUSTOM_TABLE_BIT = 0x04  # in 0x07C6: the EC follows the table at 0x0F00
APP_PRESENT_BIT = 0x01  # in 0x0741: without it a custom curve had no effect
BOOST_BIT = 0x40  # in 0x0751
BATTERY_ADDRESS = 0x07A6
CHARGE_BITS = 0x30
# Bits the service changes in bytes it shares with other settings.
MASKS = {0x0741: 0x01, 0x0751: 0xF0, 0x0727: 0x40, 0x0726: 0x80, 0x07C6: 0x04,
         0x07C5: 0x80, 0x0743: 0x07, 0x07AC: 0x02, BATTERY_ADDRESS: CHARGE_BITS}
BOOST_MASKS = {0x0751: BOOST_BIT, 0x0727: 0x00, 0x0726: 0x00}  # 0 = write it back
# Which factory table the service asks the EC for, per mode. Custom mode on a
# fresh install was recorded writing the gaming one.
FACTORY_TABLE = {"gaming": 2, "office": 3, "turbo": 1, "custom": 2}
TEST_LIMITS = {0x0783: 45, 0x0784: 55, 0x0785: 100}  # PL1, PL2, PL4 in watts

# The vendor's M1T1 curve: per fan the temperature to step up, the temperature
# to step down, and the duty in percent.
CPU_UP = (48, 52, 56, 60, 64, 68, 72, 76, 80, 85)
CPU_DOWN = (46, 50, 54, 58, 62, 66, 70, 74, 78, 82)
GPU_UP = (46, 50, 54, 58, 62, 66, 70, 74, 78, 81)
GPU_DOWN = (44, 48, 52, 56, 60, 64, 68, 72, 76, 80)
DUTY = (0, 30, 35, 40, 50, 55, 60, 70, 80, 90, 100)
# The test curve never runs slower than this, so it can be heard and is safe.
TEST_FLOOR_PERCENT = 50


@dataclass
class Step:
    address: int
    value: int
    mask: int = 0xFF


@dataclass
class Recipe:
    title: str
    expect: str
    steps: list


def pad(values: tuple, length: int, filler: int) -> list:
    return list(values) + [filler] * (length - len(values))


def fan_rows(base: int, up: tuple, down: tuple, floor: int) -> dict:
    """One fan: up temps from slot 0, down temps from slot 1, 16 duties."""
    duties = [max(percent, floor) * 2 for percent in pad(DUTY, 16, 100)]
    rows = [(base, pad(up, 16, 255)), (base + 0x11, pad(down, 15, 255)), (base + 0x20, duties)]
    return {start + slot: value for start, values in rows for slot, value in enumerate(values)}


def fan_table(floor: int) -> dict:
    return {**fan_rows(0x0F00, CPU_UP, CPU_DOWN, floor),
            **fan_rows(0x0F30, GPU_UP, GPU_DOWN, floor)}


def replay(action: str, table: dict, masks: dict = MASKS, values: dict = {}) -> list:
    """The recorded writes in order. Table bytes come from the given table.
    The app-present bit is handled as the app does it: set for a mode, and
    cleared again except in custom mode. Boost leaves it alone."""
    recorded = json.loads(RECORDED_FILE.read_text())[action]
    steps = []
    if action != "boost":
        steps.append(Step(0x0741, APP_PRESENT_BIT, APP_PRESENT_BIT))
    for address, value in recorded:
        # Gaming was recorded at the service's start, which also restores the
        # saved battery setting. That is not part of the mode.
        if address == BATTERY_ADDRESS:
            continue
        if address in FAN_TABLE:
            steps.append(Step(address, table[address]))
        else:
            steps.append(Step(address, values.get(address, value), masks.get(address, 0xFF)))
    if action not in ("boost", "custom"):
        steps.append(Step(0x0741, 0, APP_PRESENT_BIT))
    return steps


def mode(name: str, title: str, expect: str):
    return title, expect, lambda tables: replay(name, tables[FACTORY_TABLE[name]])


def charge(bits: int, title: str):
    return title, "the charge limit changes", lambda tables: [
        Step(BATTERY_ADDRESS, bits, CHARGE_BITS)]


# name -> (title, what to expect, steps from the factory tables)
RECIPES = {
    "boost": ("Fan boost on", "both fans go to full within a few seconds",
              lambda tables: replay("boost", {}, BOOST_MASKS)),
    "office": mode("office", "Office mode", "should get quieter, about 45 W under load"),
    "gaming": mode("gaming", "Gaming mode", "should settle about 75 W under load"),
    "turbo": mode("turbo", "Turbo mode", "should get louder, up to 145 W under load"),
    "custom": mode("custom", "Custom mode with its defaults", "the power button turns white"),
    "power": ("Custom mode limited to 45/55/100 W",
              "55 W under load, then 45 W after about 90 seconds",
              lambda tables: replay("custom", tables[FACTORY_TABLE["custom"]], values=TEST_LIMITS)),
    "curve": ("Custom fan curve, never below 50%", "fans stay audible at idle",
              lambda tables: replay("custom", fan_table(TEST_FLOOR_PERCENT))),
    "batt-healthy": charge(0x20, "Battery: healthy"),
    "batt-balanced": charge(0x10, "Battery: balanced"),
    "batt-full": charge(0x00, "Battery: full performance"),
}
# These need no factory table, so they work before "factory" has been run.
NO_TABLE = ("boost", "curve", "batt-healthy", "batt-balanced", "batt-full")


def build(name: str, tables: dict) -> Recipe:
    title, expect, steps = RECIPES[name]
    return Recipe(title, expect, steps(tables))
