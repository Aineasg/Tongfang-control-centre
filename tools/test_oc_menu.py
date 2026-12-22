"""Tests for oc_menu.py. They use a temporary file, never the real variable."""

import tempfile
import unittest
from pathlib import Path

import oc_menu

ATTRIBUTES = bytes([7, 0, 0, 0])


def fake_variable(supported: int, switch: int) -> bytes:
    data = bytearray(range(oc_menu.DATA_LENGTH))
    data[oc_menu.SUPPORT_OFFSET] = supported
    data[oc_menu.SWITCH_OFFSET] = switch
    return ATTRIBUTES + bytes(data)


class SetMenuTest(unittest.TestCase):
    def setUp(self):
        self.folder = tempfile.TemporaryDirectory()
        self.addCleanup(self.folder.cleanup)
        self.variable = Path(self.folder.name) / "variable"
        self.backups = Path(self.folder.name) / "backups"

    def test_hiding_changes_only_the_switch_byte_and_keeps_a_backup(self):
        before = fake_variable(supported=1, switch=1)
        self.variable.write_bytes(before)

        backup = oc_menu.set_menu(self.variable, 0, self.backups)

        after = self.variable.read_bytes()
        changed = [i for i in range(len(before)) if before[i] != after[i]]
        self.assertEqual(changed, [4 + oc_menu.SWITCH_OFFSET])
        self.assertEqual(backup.read_bytes(), before)

    def test_nothing_is_written_when_already_in_that_state(self):
        self.variable.write_bytes(fake_variable(supported=1, switch=1))
        self.assertIsNone(oc_menu.set_menu(self.variable, 1, self.backups))
        self.assertFalse(self.backups.exists())

    def test_a_variable_of_the_wrong_size_is_refused(self):
        self.variable.write_bytes(fake_variable(1, 1)[:-1])
        with self.assertRaises(oc_menu.Refused):
            oc_menu.set_menu(self.variable, 0, self.backups)

    def test_a_board_without_the_menu_is_refused(self):
        self.variable.write_bytes(fake_variable(supported=0, switch=0))
        with self.assertRaises(oc_menu.Refused):
            oc_menu.set_menu(self.variable, 1, self.backups)

    def test_an_unexpected_switch_value_is_refused(self):
        self.variable.write_bytes(fake_variable(supported=1, switch=0xFF))
        with self.assertRaises(oc_menu.Refused):
            oc_menu.set_menu(self.variable, 0, self.backups)

    def test_restore_puts_the_backup_back(self):
        before = fake_variable(supported=1, switch=1)
        self.variable.write_bytes(before)
        backup = oc_menu.set_menu(self.variable, 0, self.backups)

        oc_menu.restore(self.variable, backup)

        self.assertEqual(self.variable.read_bytes(), before)


if __name__ == "__main__":
    unittest.main()
