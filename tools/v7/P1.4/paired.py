"""Whole-round paired intervals with P1.3 scoring. Stress cases remain separate."""
from pathlib import Path
import sys

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parents[1]/'P1.3'))
from analyze import score, read, GROUPS, LIBS, EXTRA

meta, d = read(Path(sys.argv[1]))
cases = [k for g in GROUPS.values() for k in g.split()] + list(LIBS | EXTRA)
if len(cases) != 32 or len(meta['cases']) != 36 or meta['rounds'] != 10:
    raise ValueError('unexpected workload matrix')
rng = np.random.default_rng(7001)
for batch in range(len(meta['cpus'])):
    draws = rng.integers(0,10,(10000,10))
    for layout in ('0','7131','7132'):
        a,b,r = [k+'-'+layout for k in ('original','compact','rep')]
        if meta['hosts'][a] != meta['hosts'][r]:
            raise ValueError('repeat mismatch')
        pairs = [(a,'C'),(b,'C'),(b,a),(r,a),(b,'V6'),(b,'old')]
        x = np.array([[[d[batch,i,k,h]/d[batch,i,k,ref] for i in range(10)]
                       for k in cases] for h,ref in pairs])
        samples = np.concatenate([score(np.take(x,chunk,axis=-1).transpose(2,0,1,3))
                                  for chunk in np.array_split(draws,100)])
        for j,(h,ref) in enumerate(pairs):
            for i,name in enumerate(('core','extended')):
                print(batch,layout,h,ref,name,round(score(x)[j,i],5),
                      *np.quantile(samples[:,j,i],[.025,.975]).round(5))
