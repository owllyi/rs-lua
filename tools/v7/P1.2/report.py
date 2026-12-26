"""Run in the layers.py output directory. Report whole-round paired estimates."""
import csv
from pathlib import Path
import random
import statistics as s
from layers import cases


def samples(path):
    data = {}
    with open(path) as f:
        for row in csv.DictReader(f):
            key = (row['case'], row['host'], int(row['cpu']), int(row['round']))
            n = int(row['n'])
            if n in data.setdefault(key, {}):
                raise ValueError(key)
            data[key][n] = float(row['seconds'])
    return data


def delta(pair):
    n, m = sorted(pair)
    if m != 2*n:
        raise ValueError(pair)
    return (pair[m]-pair[n])/n


def totals(path):
    lines = Path(path).read_text().splitlines()
    events = next(x for x in lines if x.startswith('events:')).split()[1:]
    values = next(x for x in lines if x.startswith('totals:')).split()[1:]
    return dict(zip(events, map(int, values), strict=True))


def counts(case, host):
    a, b = [totals(f'{case}-{host}-{n}.cg') for n in (10000, 20000)]
    return [(b[k]-a[k])/10000 for k in ('Ir','Dr','Dw','Bc','Bi')]


if __name__ == '__main__':
    data = samples('long.csv')
    rng = random.Random(7001)
    for core in [2, 3]:
        draws = [rng.choices(range(20), k=20) for _ in range(10000)]
        for name in cases:
            d = {h:[1e9*delta(data[name,h,core,i]) for i in range(20)]
                 for h in ['C','V6','R','repeat']}
            med = {h:s.median(t) for h,t in d.items()}
            if min(med.values()) <= 0:
                raise ValueError((name, core, med))
            boot = sorted(s.median(d['V6'][i] for i in draw) /
                          s.median(d['C'][i] for i in draw) for draw in draws)
            print(core, name, *(round(med[h],3) for h in ('C','V6','R')),
                  *(round(x,3) for x in (med['V6']/med['C'],boot[249],boot[9750],
                                         med['repeat']/med['V6'])))
