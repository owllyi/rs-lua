"""Whole-round paired bootstrap for the P1.3 matrix (requires NumPy)."""
import csv
from pathlib import Path
import sys

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parents[3]/'benchmarks/lua-suite'))
from report import read
from run import GROUPS, LIBS, EXTRA


def score(x):
    # Last two dimensions are workloads and rounds, in suite order.
    log = np.log(np.median(x, axis=-1))
    core = log[..., :24].mean(axis=-1)
    ext = (12*core + log[..., 24:].mean(axis=-1))/13
    return np.exp(np.stack((core, ext), axis=-1))


def bootstrap(x, draws):
    points = score(x)
    values = np.concatenate([score(np.take(x, chunk, axis=-1).transpose(2,0,1,3))
                             for chunk in np.array_split(draws, 100)])
    # Pair ratios are aggregated before the interaction is computed.
    def interaction(scores):
        return scores[..., 2, :]*scores[..., 3, :]/(scores[..., 0, :]*scores[..., 1, :])
    def extra(s):
        return np.stack((interaction(s), s[..., 6, :]*s[..., 5, :]/(s[..., 9, :]*s[..., 10, :])), axis=-2)
    both = np.concatenate((values, extra(values)), axis=1)
    return np.stack([np.vstack([points,extra(points)]),
                     *np.quantile(both,[.025,.975],axis=0)],axis=-1)


def main(root):
    m,d = read(root)
    cases = [k for g in GROUPS.values() for k in g.split()] + list(LIBS | EXTRA)
    if len(cases) != 32 or len(m['cases']) != 36:
        raise ValueError('incomplete suite')
    rng = np.random.default_rng(7001)
    n = m['rounds']
    w = csv.writer(sys.stdout)
    w.writerow(['batch','layout','pair','score','ratio','low','high'])
    for b in range(len(m['cpus'])):
        draws = rng.integers(0,n,(10000,n))
        for layout in ('0','7131','7132'):
            base,a,z,az,rep = [h+'-'+layout for h in ('00','10','01','11','rep')]
            if m['hosts'][base] != m['hosts'][rep]:
                raise ValueError('repeat mismatch')
            pairs = [(a,base),(z,base),(az,base),(base,base),(rep,base),
                     (base,'C'),(az,'C'),(az,'V6'),(az,'old'),(a,'C'),(z,'C')]
            x = np.array([[[d[b,i,k,h]/d[b,i,k,r] for i in range(n)]
                           for k in cases] for h,r in pairs])
            result = bootstrap(x,draws)
            for label, row in zip(['10/00','01/00','11/00','00/00','rep/00','00/C',
                                   '11/C','11/V6','11/old','10/C','01/C','interaction','interaction_C'],result,strict=True):
                for name, values in zip(('core','extended'),row):
                    w.writerow([b,layout,label,name,*values])


if __name__ == '__main__':
    main(Path(sys.argv[1]))
