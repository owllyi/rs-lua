import math
import unittest

from intervals import estimate, GROUPS, interval


class TestIntervals(unittest.TestCase):
    def test_known_ratios(self):
        groups = {g: [[2, 2], [2, 2]] for g in GROUPS}
        groups['libraries'] = [[.5, .5]] * 8
        result = estimate(groups, [[0, 0], [1, 1], [0, 1]])
        for value in result['extended']:
            self.assertAlmostEqual(value, 2 ** (11 / 13))
        self.assertAlmostEqual(result['libraries'][0], -math.log(2) / 13)
        self.assertEqual(result['core'], (2, 2, 2))

    def test_shared_round(self):
        groups = {g: [[2, .5], [.5, 2]] for g in GROUPS}
        result = estimate(groups, [[0, 0], [1, 1]])
        self.assertEqual(result['core'], (1.25, 1, 1))
        self.assertEqual(interval(range(101)), (2.5, 97.5))


if __name__ == '__main__':
    unittest.main()
