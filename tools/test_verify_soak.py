import tempfile
import unittest
from pathlib import Path

from verify_soak import digest, verify


class SoakTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.lua = self.root / "lua"
        self.lua.write_bytes(b"test fixture")
        (self.root / "sha256").write_text(digest(self.lua))
        self.log = self.root / "day.log"
        self.cycle = "incremental 100000 40 41\ngenerational 100000 40 41\n"
        self.first = self.cycle + "heartbeat 1 1 8192\n"
        self.last = self.cycle + "heartbeat 2 66 8196\nPASS 2 66.1\n"

    def test_duration(self):
        self.log.write_text(self.first + self.last)
        verify(self.root, self.lua, 65)
        with self.assertRaises(ValueError):
            verify(self.root, self.lua)

    def test_incomplete_or_spliced(self):
        for content in (self.first, self.first * 2 + self.last,
                        self.first + self.last + self.cycle,
                        self.first + self.last.replace("66 8196", "nan 8196"),
                        self.first + self.last.replace("PASS 2", "PASS 4"),
                        self.first + self.last.replace("generational", "incremental")):
            self.log.write_text(content)
            with self.assertRaises(ValueError):
                verify(self.root, self.lua, 1)

    def test_invalid_gc_baseline(self):
        for value in ("inf", "0", "-1", "nan"):
            with self.subTest(value=value):
                self.log.write_text(self.first.replace("40 41", value + " 41") + self.last)
                with self.assertRaisesRegex(ValueError, "invalid GC record"):
                    verify(self.root, self.lua, 65)

    def test_interrupted_after_target(self):
        self.log.write_text(self.first + self.last.split("PASS")[0])
        with self.assertRaisesRegex(ValueError, "final PASS"):
            verify(self.root, self.lua, 65)

    def test_changed_binary(self):
        self.log.write_text(self.first + self.last)
        other = self.root / "other"
        other.write_bytes(b"different build")
        with self.assertRaises(ValueError):
            verify(self.root, other, 1)


if __name__ == "__main__":
    unittest.main()
