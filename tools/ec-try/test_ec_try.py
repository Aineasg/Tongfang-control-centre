"""Run: python3 -B -m unittest test_ec_try  (never touches the real EC)"""

import contextlib
import io
import sqlite3
import json
import tempfile
import unittest
from pathlib import Path

import ec_access
import ec_try
import factory
import recipes
from recipes import Step


class FakeEc:
    def __init__(self, values=None, fail_on_write=None, answers=True):
        self.values = dict(values or {})
        self.writes, self.reads = [], []
        self.fail_on_write, self.answers = fail_on_write, answers

    def read(self, address):
        self.reads.append(address)
        return self.values.get(address, 0)

    def write(self, address, value):
        if address == self.fail_on_write:
            raise ec_access.EcError("EC mailbox busy")
        self.writes.append((address, value))
        self.values[address] = value
        # The firmware's answer to the handshake: factory table number [0x0F5F].
        if self.answers and address == 0x0F5E and value == 0xC9 and self.values[0x0F5D] == 0xFD:
            self.values.update(made_up_table(self.values[0x0F5F]))


def made_up_table(number: int) -> dict:
    """A believable table that differs per number at 0x0F00."""
    table = recipes.fan_table(floor=0)
    table[0x0F00] += number
    return table


TABLES = {number: made_up_table(number) for number in (1, 2, 3)}


def make_database(path: Path):
    """The layout crates/store makes; ec-try never creates it itself."""
    with contextlib.closing(sqlite3.connect(path)) as database, database:
        database.execute("CREATE TABLE document (name TEXT NOT NULL, version INTEGER NOT NULL, "
                         "body TEXT, saved_at INTEGER NOT NULL, PRIMARY KEY (name, version))")
        database.execute("PRAGMA user_version = 1")


class Folder(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.undo_file = Path(folder.name) / "undo.json"
        self.tables_file = Path(folder.name) / "tables.db"
        make_database(self.tables_file)
        # No test may read or write the real files in the home folder.
        for name, path in (("TABLES_FILE", self.tables_file), ("UNDO_FILE", self.undo_file)):
            self.addCleanup(setattr, ec_try, name, getattr(ec_try, name))
            setattr(ec_try, name, path)

    def run_recipe(self, name, before):
        ec = FakeEc(dict(before))
        ec_try.apply(ec, recipes.build(name, TABLES).steps, self.undo_file)
        return ec

    def said(self, ec, arguments):
        output = io.StringIO()
        with contextlib.redirect_stdout(output):
            ec_try.command(ec, arguments)
        return output.getvalue()


class ApplyTest(Folder):
    def test_writes_every_step_like_the_app_changing_only_masked_bits(self):
        ec = FakeEc({0x751: 0xA1, 0x783: 0})
        ec_try.apply(ec, [Step(0x751, 0x40, mask=0x40), Step(0x783, 0)], self.undo_file)
        self.assertEqual(ec.writes, [(0x751, 0xE1), (0x783, 0)])

    def test_undo_restores_only_what_differs_and_removes_the_file(self):
        ec = FakeEc({0x751: 0xA0, 0x783: 0})
        ec_try.apply(ec, [Step(0x751, 0), Step(0x783, 0)], self.undo_file)
        ec.writes.clear()
        ec_try.undo(ec, self.undo_file)
        self.assertEqual(ec.writes, [(0x751, 0xA0)])
        self.assertFalse(self.undo_file.exists())

    def test_originals_are_saved_even_if_a_write_fails(self):
        ec = FakeEc({0x751: 0xA0, 0x783: 1}, fail_on_write=0x783)
        with self.assertRaises(ec_access.EcError):
            ec_try.apply(ec, [Step(0x751, 0), Step(0x783, 66)], self.undo_file)
        saved = json.loads(self.undo_file.read_text())
        self.assertEqual(saved, [[0x751, 0xA0], [0x783, 1]])

    def test_refuses_a_second_experiment_before_undo(self):
        ec = FakeEc()
        ec_try.apply(ec, [Step(0x783, 66)], self.undo_file)
        with self.assertRaises(ec_access.EcError):
            ec_try.apply(ec, [Step(0x783, 77)], self.undo_file)

    def test_an_unused_table_is_neither_read_nor_restored(self):
        ec = self.run_recipe("office", {0x7C6: 0})
        self.assertFalse([a for a in ec.reads if a in recipes.FAN_TABLE])
        ec.writes.clear()
        ec_try.undo(ec, self.undo_file)
        self.assertFalse([a for a, _ in ec.writes if a in recipes.FAN_TABLE])
        self.assertEqual(ec.values[0x7C6], 0)

    def test_a_table_in_use_is_restored_before_it_is_switched_on(self):
        ec = self.run_recipe("office", {0x7C6: 4, 0x0F00: 99})
        ec.writes.clear()
        ec_try.undo(ec, self.undo_file)
        self.assertEqual(ec.values[0x0F00], 99)
        self.assertEqual((ec.writes[0], ec.writes[-1]), ((0x7C6, 0), (0x7C6, 4)))


class AsRecordedTest(Folder):
    """The vendor service's own writes, recorded on 2026-12-19."""

    def test_each_button_writes_the_same_addresses_in_the_same_order(self):
        recorded = json.loads(recipes.RECORDED_FILE.read_text())
        for name in ("office", "gaming", "turbo", "custom", "boost"):
            steps = recipes.build(name, TABLES).steps
            # The battery byte in the gaming recording is not part of the mode.
            expected = [address for address, _ in recorded[name] if address != recipes.BATTERY_ADDRESS]
            before = [] if name == "boost" else [0x741]
            after = [] if name in ("boost", "custom") else [0x741]
            self.assertEqual([s.address for s in steps], before + expected + after, name)

    def test_each_mode_writes_its_own_factory_table_and_switches_it_on(self):
        for name, number, mode_byte in (("gaming", 2, 0x00), ("office", 3, 0xA0),
                                        ("turbo", 1, 0x10)):
            self.undo_file.unlink(missing_ok=True)
            ec = self.run_recipe(name, {0x751: 0x40, 0x727: 0xC0, 0x726: 0x80})
            self.assertEqual(ec.values[0x751], mode_byte, name)  # boost ends
            self.assertEqual(ec.values[0x741] & 1, 0, name)
            self.assertEqual((ec.values[0x727], ec.values[0x726]), (0x80, 0x00))
            self.assertEqual(ec.values[0x0F00], 48 + number)
            self.assertEqual(ec.values[0x7C6] & 4, 4)

    def test_boost_changes_only_the_boost_bit(self):
        ec = self.run_recipe("boost", {0x751: 0xA0, 0x727: 0xC0, 0x726: 0x80})
        self.assertEqual(ec.writes, [(0x751, 0xE0), (0x727, 0xC0), (0x726, 0x80)])

    def test_power_is_custom_mode_with_45_55_100(self):
        ec = self.run_recipe("power", {})
        self.assertEqual([ec.values[a] for a in (0x783, 0x784, 0x785)], [45, 55, 100])
        self.assertEqual(ec.values[0x727] & 0x40, 0x40)

    def test_battery_recipes_touch_only_bits_4_and_5(self):
        for name, value in (("batt-healthy", 0x29), ("batt-balanced", 0x19), ("batt-full", 0x09)):
            self.undo_file.unlink(missing_ok=True)
            self.assertEqual(self.run_recipe(name, {0x7A6: 0x09}).values[0x7A6], value)


class CurveTest(Folder):
    def test_table_layout_matches_the_recorded_vendor_writes(self):
        table = recipes.fan_table(floor=0)
        for address, value in ((0x0F00, 48), (0x0F09, 85), (0x0F0A, 255), (0x0F11, 46),
                               (0x0F1A, 82), (0x0F20, 0), (0x0F21, 60), (0x0F2F, 200),
                               (0x0F30, 46), (0x0F39, 81), (0x0F41, 44), (0x0F5F, 200)):
            self.assertEqual(table[address], value, hex(address))
        self.assertEqual(len(table), 94)

    def test_curve_is_never_quieter_than_the_vendor_one(self):
        vendor = recipes.fan_table(floor=0)
        for address, value in recipes.fan_table(floor=50).items():
            if 0x0F20 <= address < 0x0F30 or address >= 0x0F50:
                self.assertGreaterEqual(value, max(vendor[address], 100))
            else:
                self.assertEqual(value, vendor[address])


class FactoryTest(Folder):
    def test_asks_for_tables_2_3_1_as_the_app_does(self):
        ec = FakeEc()
        tables = factory.read_all(ec)
        handshakes = [v for a, v in ec.writes if a == 0x0F5F]
        self.assertEqual(handshakes, [2, 3, 1])
        self.assertEqual([tables[n][0x0F00] for n in (1, 2, 3)], [49, 50, 51])
        factory.save(tables, self.tables_file)
        self.assertEqual(factory.load(self.tables_file), tables)

    def test_refuses_while_a_table_is_switched_on(self):
        ec = FakeEc({0x7C6: 4})
        with self.assertRaises(ec_access.EcError):
            factory.read_all(ec)
        self.assertEqual(ec.writes, [])

    def test_gives_up_if_the_ec_never_answers(self):
        with self.assertRaises(ec_access.EcError):
            factory.read_all(FakeEc(answers=False))

    def test_rejects_a_table_that_would_stop_the_fans(self):
        for bad in ({a: 2 for a in recipes.FAN_TABLE}, {a: 0 for a in recipes.FAN_TABLE}):
            factory.save({1: bad, 2: bad, 3: bad}, self.tables_file)
            with self.assertRaisesRegex(ec_access.EcError, "not a believable"):
                factory.load(self.tables_file)

    def test_missing_tables_say_what_to_run(self):
        with self.assertRaisesRegex(ec_access.EcError, "factory"):
            factory.load(self.tables_file)


class CommandTest(Folder):
    def test_a_bare_name_points_to_run(self):
        for arguments in (["curve"], ["curve", "--help"], ["curve", "5"]):
            self.assertIn('ec_try.py" run curve', self.said(None, arguments))

    def test_run_undo_points_to_undo(self):
        self.assertIn('ec_try.py" undo', self.said(None, ["run", "undo"]))

    def test_fans_shows_percent_and_rpm_without_writing(self):
        ec = FakeEc({0x75B: 100, 0x75C: 90, 0x464: 0x09, 0x465: 0x37,
                     0x46C: 0x09, 0x46B: 0x2D})
        output = self.said(ec, ["fans"])
        self.assertIn("CPU fan: 50% 2359 RPM", output)
        self.assertIn("GPU fan: 45% 2349 RPM", output)
        self.assertEqual(ec.writes, [])


class FactoryCommandTest(Folder):
    def test_asks_before_writing_anything(self):
        ec = FakeEc()
        ec_try.command(ec, ["factory"], ask=lambda _: "no")
        self.assertEqual(ec.writes, [])


class PutBackTest(Folder):
    def test_undo_leaves_your_fan_table_on_after_a_recipe_that_ignores_it(self):
        ec = self.run_recipe("boost", {0x7C6: 4})
        ec_try.undo(ec, self.undo_file)
        self.assertEqual(ec.values[0x7C6], 4)

    def test_factory_puts_the_start_bytes_back(self):
        ec = FakeEc({0x741: 0x81})
        ec_try.read_factory(ec)
        self.assertEqual([ec.values[a] for a in (0x709, 0x708, 0x741)], [0, 0, 0x81])
        self.assertFalse(self.undo_file.exists())

    def test_a_factory_read_that_fails_can_be_undone(self):
        ec = FakeEc({0x741: 0x81}, answers=False)
        with self.assertRaises(ec_access.EcError):
            ec_try.read_factory(ec)
        ec_try.undo(ec, self.undo_file)
        self.assertEqual(ec.values[0x741], 0x81)


class MainTest(Folder):
    def test_the_hint_after_a_stop_runs_from_any_folder(self):
        board = self.undo_file.with_name("board")
        board.write_text(ec_try.BOARD)
        self.undo_file.write_text("{}")

        def no_hardware():
            return FakeEc()

        for owner, name, value in ((ec_try, "BOARD_FILE", board), (ec_access, "AcpiEc", no_hardware),
                                   (ec_try.sys, "argv", ["ec_try.py", "factory"])):
            self.addCleanup(setattr, owner, name, getattr(owner, name))
            setattr(owner, name, value)
        with self.assertRaises(SystemExit) as stop:
            ec_try.main()
        self.assertIn(f"{ec_try.THIS} undo", str(stop.exception.code))


class AccessTest(unittest.TestCase):
    def test_encodes_like_the_app(self):
        self.assertEqual(ec_access.read_command(0x751), r"\_SB.AMW0.WMBC 0 4 1099511629649")
        self.assertEqual(ec_access.write_command(0x783, 66), r"\_SB.AMW0.WMBC 0 4 4327299")

    def test_decodes_replies_and_rejects_errors(self):
        self.assertEqual(ec_access.decode("{0xa0, 0x00, 0x00, 0x00}\0"), 0xA0)
        self.assertEqual(ec_access.decode("0x42"), 0x42)
        for bad in ("Error: AE_NOT_FOUND", "{0xfe, 0xfe, 0xfe, 0xfe}", "", "not called"):
            with self.assertRaises(ec_access.EcError):
                ec_access.decode(bad)


if __name__ == "__main__":
    unittest.main()
