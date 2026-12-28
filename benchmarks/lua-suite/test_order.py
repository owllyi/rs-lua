"""Verify position and directed adjacency balance for every complete block."""
import random
import unittest
from collections import Counter
from itertools import permutations

from run import balanced_orders


class ScheduleTests(unittest.TestCase):
    def test_balanced_blocks(self):
        for n in range(2, 10):
            hosts = list(range(n))
            copies = 1 + n % 2
            block = copies * n
            rows = balanced_orders(hosts, block * 2, random.Random(17))
            self.assertEqual(len(rows), block * 2)
            for part in (rows[:block], rows[block:]):
                for row in part:
                    self.assertCountEqual(row, hosts)
                for column in zip(*part):
                    self.assertCountEqual(column, hosts * copies)
                pairs = Counter(pair for row in part for pair in zip(row, row[1:]))
                self.assertEqual(pairs, Counter(list(permutations(hosts, 2)) * copies))

    def test_incomplete_block(self):
        with self.assertRaises(ValueError):
            balanced_orders(["a", "b", "c"], 3, random.Random(1))


if __name__ == "__main__":
    unittest.main()
