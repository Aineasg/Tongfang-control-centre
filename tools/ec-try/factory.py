"""Ask the EC for its factory fan tables, the way the vendor service does."""

import contextlib
import json
import sqlite3
import time
from pathlib import Path

import ec_access
import recipes

NUMBER, PASSWORD_LOW, PASSWORD_HIGH = 0x0F5F, 0x0F5D, 0x0F5E
PASSWORD = (0xFD, 0xC9)
# Recorded from the service's start, in this order, before the first request.
APP_START = ((0x0709, 0x05), (0x0708, 0x01), (0x0741, 0x80))
REQUEST_ORDER = (2, 3, 1)
# Each try is two paced reads, so this is several seconds.
ANSWER_TRIES = 20
# A real table reaches at least half speed (duty is percent times two) and its
# first temperature step is a plausible one, for both fans.
LEAST_TOP_DUTY = 100
FIRST_STEP_RANGE = range(30, 90)


def check(number: int, table: dict) -> dict:
    """Refuse bytes that would leave the fans stopped if written back."""
    for base in (0x0F00, 0x0F30):
        top_duty = max(table.get(base + 0x20 + slot, 0) for slot in range(16))
        if top_duty < LEAST_TOP_DUTY or table.get(base) not in FIRST_STEP_RANGE:
            raise ec_access.EcError(f"factory table {number} is not a believable fan table")
    return table


def request(ec, number: int) -> dict:
    """One table: the EC copies it over 0x0F00-0x0F5F, erasing the password."""
    ec.write(NUMBER, number)
    ec.write(PASSWORD_LOW, PASSWORD[0])
    ec.write(PASSWORD_HIGH, PASSWORD[1])
    for _ in range(ANSWER_TRIES):
        if (ec.read(PASSWORD_LOW), ec.read(PASSWORD_HIGH)) != PASSWORD:
            return check(number, {address: ec.read(address) for address in recipes.FAN_TABLE})
    raise ec_access.EcError(f"the EC did not hand out factory table {number}")


def read_all(ec) -> dict:
    """{number: {address: byte}} for the three tables."""
    if ec.read(0x07C6) & recipes.CUSTOM_TABLE_BIT:
        raise ec_access.EcError("a fan table is switched on: run undo first")
    for address, value in APP_START:
        ec.write(address, value)
    return {number: request(ec, number) for number in REQUEST_ORDER}


NAME = "factory_tables"


def connect(path: Path):
    """The Control Centre's database. It is made by the app, never here, so that
    the app's import of older files is not skipped."""
    if not path.exists():
        raise ec_access.EcError("no database yet: start the Control Centre once first")
    return contextlib.closing(sqlite3.connect(path, timeout=3))


def save(tables: dict, path: Path):
    listed = {str(number): sorted(table.items()) for number, table in tables.items()}
    with connect(path) as database, database:
        database.execute(
            "INSERT INTO document (name, version, body, saved_at) "
            "SELECT ?, coalesce(max(version), 0) + 1, ?, ? FROM document WHERE name = ?",
            (NAME, json.dumps(listed), int(time.time()), NAME))


def load(path: Path) -> dict:
    missing = "no factory tables yet: run  ec_try.py factory  first"
    with connect(path) as database:
        row = database.execute("SELECT body FROM document WHERE name = ? "
                               "ORDER BY version DESC LIMIT 1", (NAME,)).fetchone()
    if row is None or row[0] is None:
        raise ec_access.EcError(missing)
    listed = json.loads(row[0])
    return {int(number): check(int(number), {address: value for address, value in pairs})
            for number, pairs in listed.items()}
