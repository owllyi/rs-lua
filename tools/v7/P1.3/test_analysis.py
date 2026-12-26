import unittest

import numpy as np

from analyze import bootstrap, score


class Analysis(unittest.TestCase):
    def test_weights(self):
        x = np.ones((32, 10))
        x[24:] = 2
        np.testing.assert_allclose(score(x), [1,2**(1/13)])

    def test_interaction(self):
        ratios = [2,3,4,1,1,5,20,1,1,10,15]
        x = np.broadcast_to(np.array(ratios)[:,None,None],(11,32,10))
        draws = np.random.default_rng(7001).integers(0,10,(100,10))
        np.testing.assert_allclose(bootstrap(x,draws)[-2:], 2/3)


if __name__ == '__main__':
    unittest.main()
