"""Negative controls for native soak completion and ownership checks."""
import csv
import tempfile
import unittest
from pathlib import Path

from verify_native_soak import HEADER, digest, verify


class NativeSoakLog(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.path = Path(tmp.name)
        self.log = self.path / "run.csv"
        self.rows = [
            [1, 2.001, 1.99, "incremental", 64, 1, 900, 700, 1024,
             66, 66, 64, 64, 32, 32],
            [2, 3.000, 0.98, "generational", 80, 2, 800, 700, 1020,
             84, 84, 80, 80, 40, 40],
        ]
        self.inputs = ["librs_lua.rlib", "native_soak.rs", "native_soak.sh"]
        for name in self.inputs:
            (self.path / name).write_text(name)
        (self.path / "exit").write_text("0\n")
        (self.path / "stderr.log").touch()
        self.save()

    def save(self):
        with self.log.open("w", newline="") as stream:
            csv.writer(stream).writerows([HEADER, *self.rows])
        (self.path / "digests").write_text("".join(
            f"{digest(self.path / name)}  {name}\n" for name in self.inputs + ["run.csv"]
        ))

    def test_complete_with_short_final_interval(self):
        result = verify(self.path, 3, 2, self.path / self.inputs[0])
        self.assertEqual((result["cycles"], result["oom_recoveries"]), (80, 2))
        self.assertEqual(result["rss_kib"], [1020, 1024])

    def test_failure_after_last_row(self):
        (self.path / "exit").write_text("1\n")
        with self.assertRaisesRegex(ValueError, "shutdown"):
            verify(self.path, 3, 2)

    def test_wrong_candidate_or_changed_inputs(self):
        with self.assertRaisesRegex(ValueError, "candidate"):
            verify(self.path, 3, 2, self.path / "exit")
        for name in self.inputs + ["run.csv"]:
            with self.subTest(name=name):
                f = self.path / name
                data = f.read_bytes()
                f.write_bytes(data + b"changed")
                with self.assertRaises(ValueError):
                    verify(self.path, 3, 2)
                f.write_bytes(data)

    def test_truncated_and_duplicated_logs(self):
        self.rows.pop()
        self.save()
        with self.assertRaisesRegex(ValueError, "duration"):
            verify(self.path, 3, 2)
        self.rows.append(self.rows[0])
        self.save()
        with self.assertRaisesRegex(ValueError, "segment"):
            verify(self.path, 3, 2)

    def test_missing_digest(self):
        (self.path / "digests").write_text("")
        with self.assertRaises(ValueError):
            verify(self.path, 3, 2)

    def test_corrupt_counters_and_clock(self):
        for index, value in [(1, "nan"), (1, 2.0), (2, -1), (2, 3), (3, "incremental"),
                             (4, 64), (4, 81), (5, 1), (6, 0), (7, 0), (8, 0),
                             *[(i, 3) for i in range(9, 15)]]:
            with self.subTest(index=index, value=value):
                previous = self.rows[-1][index]
                self.rows[-1][index] = value
                self.save()
                with self.assertRaises(ValueError):
                    verify(self.path, 3, 2)
                self.rows[-1][index] = previous


if __name__ == "__main__":
    unittest.main()
