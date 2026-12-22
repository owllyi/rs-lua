import io
import tempfile
from contextlib import redirect_stdout
from unittest.mock import patch
import unittest
from pathlib import Path

from perf_gate import PACKAGES, main, read_samples, summarize


class PerformanceGate(unittest.TestCase):
    def test_strict_target(self):
        for before, after, normal, strict in [
            (110, 110, 0, 0),  # exactly on the C target
            (111, 111, 0, 1),  # unchanged, still too slow
            (90, 100, 1, 1),   # meets the C target but regresses
        ]:
            rows = [dict(c=100, before=before, after=after)] * 12
            with patch("perf_gate.read_samples", return_value=[("case", rows)]):
                with redirect_stdout(io.StringIO()):
                    self.assertEqual(main(["runtime", "pipeline"]), normal)
                    self.assertEqual(main(["runtime", "pipeline", "--require-c-target"]), strict)

    def test_plan_threshold_is_independent_of_regression(self):
        for old, new, initial, planned in [
            (105, 105, 0, 0), (106, 105.001, 0, 1), (110, 110, 0, 1),
            (111, 110.001, 1, 1), (90, 100, 1, 1)
        ]:
            rows = [dict(c=100, before=old, after=new)] * 12
            with patch("perf_gate.read_samples", return_value=[("case", rows)]):
                with redirect_stdout(io.StringIO()):
                    args = ["runtime", "pipeline"]
                    self.assertEqual(main(args + ["--require-c-target"]), initial)
                    self.assertEqual(main(args + ["--require-plan-target"]), planned)

    def test_extra_cases_are_additive(self):
        ok = [dict(c=100, before=100, after=100)] * 12
        slow = [dict(c=100, before=80, after=100)] * 12
        args = ["runtime", "pipeline", "--extra", "extra", "--extra-cases", "space_runs"]
        for failing in range(3):
            runs = [[("case", slow if i == failing else ok)] for i in range(3)]
            with patch("perf_gate.read_samples", side_effect=runs) as read:
                with redirect_stdout(io.StringIO()):
                    self.assertEqual(main(args), 1)
                read.assert_called_with(Path("extra"), False, runtime_cases=["space_runs"])

    def test_missing_extra_case(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "extra.csv"
            path.write_text("case,round,host,result,cpu_ms\n")
            with self.assertRaisesRegex(ValueError, "space_runs: incomplete run"):
                list(read_samples(path, False, runtime_cases=["space_runs"]))

    def test_noise_and_regression(self):
        for count, expected in [(9, False), (10, True)]:
            rows = [dict(c=100, before=100, after=111 if i < count else 105)
                    for i in range(12)]
            self.assertEqual(summarize(rows)[1:], (1.11, 1.11, count, expected))

    def test_median_of_paired_ratios(self):
        rows = [dict(c=c, before=c, after=a)
                for c, a in [(1, 2), (10, 10), (100, 200)]] * 4
        self.assertEqual(summarize(rows)[1:3], (2, 2))

    def test_invalid_data(self):
        header = "package,round,c,before,after,checksum\n"
        row = "dkjson/pipeline,1,1,1,1,42\n"
        with tempfile.TemporaryDirectory() as root:
            path = Path(root) / "pipeline.csv"
            for extra, error in [("", "incomplete"), (row, "Invalid sample"),
                                 ("dkjson/pipeline,2,1,1,nan,42\n", "Invalid sample"),
                                 ("dkjson/pipeline,2,1,1,1,43\n", "inconsistent")]:
                path.write_text(header + row + extra)
                with self.assertRaisesRegex(ValueError, error):
                    list(read_samples(path, True))

    def test_seeded_inputs(self):
        header = "package,round,c,before,after,checksum,seed,bytes,payload_sha256\n"
        rows = "".join(
            f"{pkg}/pipeline,{i+1},1,1,1,42,{(i * 0x9e3779b9) & 0xffffffff},5174,{'a'*64}\n"
            for pkg in PACKAGES for i in range(12))
        with tempfile.TemporaryDirectory() as root:
            path = Path(root) / "seeded.csv"
            path.write_text(header + rows)
            self.assertEqual(len(list(read_samples(path, True))), len(PACKAGES))
            for old, new in [(",seed,", ","), (",0,5174,", ",1,5174,"),
                             (",5174,", ",0,"), ("a"*64, "x"*64)]:
                path.write_text((header + rows).replace(old, new, 1))
                with self.assertRaisesRegex(ValueError, "seeded benchmark"):
                    list(read_samples(path, True))
