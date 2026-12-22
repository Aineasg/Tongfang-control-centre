#!/usr/bin/env python3
"""Try one thing the official Control Center does, then put it back.

    python3 ec_try.py list            what can be tried
    python3 ec_try.py fans            read only: fan percent and RPM now
    python3 ec_try.py factory         ask the EC for its own fan tables (do this first)
    python3 ec_try.py plan NAME       read only: show what would change
    python3 ec_try.py run NAME        do it (asks first)
    python3 ec_try.py undo            restore the values from before

Stop the Control Center service first, so only one thing talks to the EC:
    systemctl --user stop control-center
"""

import json
import os
import sys
from pathlib import Path

import ec_access
import factory
import recipes

BOARD_FILE = Path("/sys/class/dmi/id/board_name")
BOARD = "X6RP57TW"
UNDO_FILE = Path.home() / ".local/state/control-center/ec_try_undo.json"
TABLES_FILE = Path(os.environ.get("CONTROL_CENTER_DB")
                   or Path.home() / "Github/control centre/data/control-center.db")
# Printed in hints, so they work from any folder.
THIS = f'python3 "{Path(__file__).resolve()}"'


def table_is_on(ec) -> bool:
    return bool(ec.read(0x07C6) & recipes.CUSTOM_TABLE_BIT)


def plan(ec, steps: list) -> list:
    """(address, old, new) for every write, in order. Like the app, unchanged
    bytes are written too. old is None for bytes of a table that is not in use."""
    keep_table = table_is_on(ec)
    current, changes = {}, []
    for step in steps:
        unused = step.address in recipes.FAN_TABLE and not keep_table
        if step.address not in current and not unused:
            current[step.address] = ec.read(step.address)
        old = current.get(step.address)
        new = ((old or 0) & ~step.mask & 0xFF) | (step.value & step.mask)
        changes.append((step.address, old, new))
        if old is not None:
            current[step.address] = new
    return changes


def apply(ec, steps: list, undo_file: Path, changes: list = None):
    if undo_file.exists():
        raise ec_access.EcError("an experiment is still applied: run undo first")
    changes = changes if changes is not None else plan(ec, steps)
    originals = {}
    for address, old, _ in changes:
        if old is not None:
            originals.setdefault(address, old)
    # Saved before the first write, so a failure halfway can still be undone.
    undo_file.parent.mkdir(parents=True, exist_ok=True)
    undo_file.write_text(json.dumps([list(item) for item in originals.items()]))
    for address, _, new in changes:
        ec.write(address, new)


def restore(ec, address: int, old: int):
    if ec.read(address) != old:
        ec.write(address, old)


def undo(ec, undo_file: Path):
    """The fan table is off while anything changes and comes back on last."""
    if not undo_file.exists():
        raise ec_access.EcError("nothing to undo")
    originals = dict(json.loads(undo_file.read_text()))
    control = ec.read(0x07C6)
    if control & recipes.CUSTOM_TABLE_BIT:
        ec.write(0x07C6, control & ~recipes.CUSTOM_TABLE_BIT)
    for address, old in originals.items():
        if address in recipes.FAN_TABLE:
            restore(ec, address, old)
    for address, old in reversed(originals.items()):
        if address not in recipes.FAN_TABLE and address != 0x07C6:
            restore(ec, address, old)
    # Recipes that never touch 0x07C6 leave it as it was read above.
    restore(ec, 0x07C6, originals.get(0x07C6, control))
    undo_file.unlink()


def show_plan(recipe, changes: list):
    table = sum(address in recipes.FAN_TABLE for address, _, _ in changes)
    print(f"{recipe.title}\nExpect: {recipe.expect}")
    print(f"{len(changes)} writes ({table} of them fan table), in the app's order:")
    for address, old, new in changes:
        if address not in recipes.FAN_TABLE:
            print(f"  0x{address:04X}: 0x{old:02X} -> 0x{new:02X}")


def hint(arguments: list) -> str:
    """The command the user most likely meant, else the help."""
    if "undo" in arguments:
        return f"To put things back: {THIS} undo"
    for name in arguments:
        if name in recipes.RECIPES:
            return f"To try it: {THIS} run {name}"
    return __doc__


def show_fans(ec):
    """Read only. Duty is percent times two; the second RPM is stored high byte last."""
    for name, duty, high, low in (("CPU", 0x075B, 0x0464, 0x0465),
                                  ("GPU", 0x075C, 0x046C, 0x046B)):
        print(f"{name} fan: {ec.read(duty) // 2}% {(ec.read(high) << 8) + ec.read(low)} RPM")


def read_factory(ec) -> dict:
    """The start writes are recorded first, so they are put back afterwards,
    and by undo if the reading fails halfway."""
    if table_is_on(ec):
        raise ec_access.EcError("a fan table is switched on: run undo first")
    originals = [(address, ec.read(address)) for address, _ in factory.APP_START]
    UNDO_FILE.parent.mkdir(parents=True, exist_ok=True)
    UNDO_FILE.write_text(json.dumps(originals))
    tables = factory.read_all(ec)
    undo(ec, UNDO_FILE)
    return tables


def show_factory(ec):
    tables = read_factory(ec)
    factory.save(tables, TABLES_FILE)
    for name, number in recipes.FACTORY_TABLE.items():
        if name != "custom":
            table = tables[number]
            steps = [f"{table[0x0F00 + i]}C:{table[0x0F21 + i] // 2}%" for i in range(10)]
            print(f"{name:7} CPU fan from {table[0x0F20] // 2}%, then " + " ".join(steps))


def experiment(ec, verb: str, name: str, ask):
    tables = {} if name in recipes.NO_TABLE else factory.load(TABLES_FILE)
    recipe = recipes.build(name, tables)
    changes = plan(ec, recipe.steps)
    show_plan(recipe, changes)
    if verb == "run" and ask("Type yes to write to your EC: ") == "yes":
        apply(ec, recipe.steps, UNDO_FILE, changes)
        print(f"Done. Put it back with: {THIS} undo")


def command(ec, arguments: list, ask=input):
    if arguments == ["list"]:
        for name, (title, _, _) in recipes.RECIPES.items():
            print(f"{name:14} {title}")
    elif arguments == ["fans"]:
        show_fans(ec)
    elif arguments == ["factory"]:
        if UNDO_FILE.exists():
            raise ec_access.EcError("an experiment is still applied: run undo first")
        if ask("This writes 12 bytes to your EC, then puts 3 back. Type yes: ") == "yes":
            show_factory(ec)
    elif arguments == ["undo"]:
        undo(ec, UNDO_FILE)
        print("Restored.")
    elif len(arguments) == 2 and arguments[0] in ("plan", "run") and arguments[1] in recipes.RECIPES:
        experiment(ec, *arguments, ask)
    else:
        print(hint(arguments))


def main():
    if BOARD_FILE.read_text().strip() != BOARD:
        sys.exit(f"These values are only known for the {BOARD}. Nothing done.")
    try:
        command(ec_access.AcpiEc(), sys.argv[1:])
    except ec_access.EcError as error:
        sys.exit(f"Stopped: {error}\nIf anything was written, run: {THIS} undo")


if __name__ == "__main__":
    main()
