"""Exercise reporting without requiring Lua or any external packages."""
import csv
import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from report import read


class ReportTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        cases = dict(first="one", second="one", third="two",
                     skew="stress", codec="libraries")
        meta = dict(cases=cases, cpus=["auto"], rounds=1, hosts={"C":"a", "B":"b"})
        (self.root/"meta.json").write_text(json.dumps(meta))
        self.rows = [[0, 0, case, host, 2, 3, 6, ms]
                     for case, ratio in zip(cases, (1, 4, 8, 100, 1))
                     for host, ms in (("C", 1), ("B", ratio))]

    def save(self):
        with (self.root/"time.csv").open("w", newline="") as f:
            w = csv.writer(f)
            w.writerow("batch round case host reps warm checksum ms".split())
            w.writerows(self.rows)

    def test_weights(self):
        self.save()
        out = subprocess.check_output(
            [sys.executable, Path(__file__).with_name("report.py"), self.root], text=True)
        ratios = {r["name"]:float(r["ratio"]) for r in csv.DictReader(out.splitlines())}
        self.assertEqual(ratios["one"], 2)
        self.assertEqual(ratios["core"], 4)
        self.assertAlmostEqual(ratios["extended"], 16**(1/3), places=5)
        self.assertEqual(ratios["stress"], 100)

    def test_missing(self):
        self.rows.pop()
        self.save()
        with self.assertRaises(ValueError):
            read(self.root)

    def test_duplicate(self):
        self.rows.append(self.rows[0])
        self.save()
        with self.assertRaises(ValueError):
            read(self.root)

    def test_invalid(self):
        for index, value in [(4, 3), (5, 0), (6, 0), (7, 0), (7, "nan"), (7, "inf")]:
            with self.subTest(index=index, value=value):
                old = self.rows[0][index]
                self.rows[0][index] = value
                self.save()
                with self.assertRaises(ValueError):
                    read(self.root)
                self.rows[0][index] = old


if __name__ == "__main__":
    unittest.main()
