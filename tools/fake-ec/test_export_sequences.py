"""Run: python3 -B -m unittest test_export_sequences"""

import unittest

import export_sequences

REPORT = """######## OFFICE mode
=== service start (listening: True) (3 reads)
W 0x0741 = 0x80 (was 0x80)
W 0x0741 = 0x81 (was 0x80)
W 0x0751 = 0x00 (was 0xA0)
=== OFFICE mode (1 reads)
W 0x0751 = 0xA0 (was 0x00)
=== fan boost on (0 reads)
W 0x0751 = 0xE0 (was 0xA0)
######## TURBO mode
=== TURBO mode (0 reads)
W 0x0751 = 0x10 (was 0x00)
######## custom fan curves
=== enter CUSTOM mode (0 reads)
W 0x0727 = 0xC0 (was 0x80)
""".splitlines(keepends=True)


class ExportTest(unittest.TestCase):
    def test_takes_each_button_and_the_start_after_the_app_announces_itself(self):
        actions = export_sequences.export(REPORT)
        self.assertEqual(actions["office"], [(0x751, 0xA0)])
        self.assertEqual(actions["boost"], [(0x751, 0xE0)])
        self.assertEqual(actions["custom"], [(0x727, 0xC0)])
        self.assertEqual(actions["gaming"], [(0x741, 0x81), (0x751, 0x00)])


if __name__ == "__main__":
    unittest.main()
