import csv
from pathlib import Path
import tempfile
import unittest

from v5_matrix_report import HOSTS, WORKLOADS, ratios, read_batch


class MatrixTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.path = Path(tmp.name) / 'batch.csv'
        self.rows = [[case, i, host, '42', 100 + i, 200 + i]
                     for case in WORKLOADS for i in range(12) for host in HOSTS]

    def read(self, rows, expected=None):
        with self.path.open('w', newline='') as f:
            writer = csv.writer(f)
            writer.writerow(['case', 'round', 'host', 'result', 'cpu_ms', 'wall_ms'])
            writer.writerows(rows)
        return read_batch(self.path, {} if expected is None else expected)

    def test_paired_ratios_and_threshold(self):
        for row in self.rows:
            if row[2] == 'v5' and row[1] < 10:
                row[4] *= 2
        batch = self.read(self.rows)
        self.assertEqual(ratios(batch, 'p01', 'main', 0), (2, 0, 10))
        self.assertEqual(ratios(batch, 'p01', 'main', 1), (1, 0, 0))

    def test_invalid_data(self):
        for rows in (self.rows[1:], self.rows + self.rows[:1]):
            with self.assertRaises(ValueError):
                self.read(rows)
        for value in (0, -1, 'inf', 'nan'):
            self.rows[0][4] = value
            with self.assertRaises(ValueError):
                self.read(self.rows)

    def test_batch_result_mismatch(self):
        with self.assertRaises(ValueError):
            self.read(self.rows, {'p01': '43'})


if __name__ == '__main__':
    unittest.main()
