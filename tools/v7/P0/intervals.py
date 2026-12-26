"""Paired, whole-round bootstrap for the frozen V7 suite. Run with Python 3.10+."""
import argparse
import math
import random
import statistics
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / 'benchmarks/lua-suite'))
from report import read
from run import GROUPS, LIBS, EXTRA, digest


def scores(groups, indices):
    logs = {}
    for group, cases in groups.items():
        logs[group] = sum(math.log(statistics.median([row[i] for i in indices]))
                          for row in cases) / len(cases)
    core = math.exp(sum(logs[g] for g in GROUPS) / len(GROUPS))
    contribution = {g: v / len(logs) for g, v in logs.items()}
    return dict(core=core, extended=math.exp(sum(contribution.values())), **contribution)


def interval(values):
    ordered = sorted(values)
    def percentile(p):
        pos = p * (len(ordered) - 1)
        lo = int(pos)
        return ordered[lo] + (ordered[math.ceil(pos)] - ordered[lo]) * (pos - lo)
    return percentile(.025), percentile(.975)


def estimate(groups, draws):
    n = len(groups['game'][0])
    point = scores(groups, range(n))
    samples = {key: [] for key in point}
    for indices in draws:
        for key, value in scores(groups, indices).items():
            samples[key].append(value)
    return {key: (point[key], *interval(values)) for key, values in samples.items()}


def validate(meta):
    expected = {case: g for g, names in GROUPS.items() for case in names.split()}
    expected.update(dict.fromkeys(LIBS | EXTRA, 'libraries'))
    expected.update(dict.fromkeys('small hot wide skew'.split(), 'stress'))
    if meta['cases'] != expected or set(meta['fixtures']) != set(LIBS | EXTRA):
        raise ValueError('incomplete suite')
    if meta['hosts']['V6'] != meta['hosts']['V6r']:
        raise ValueError('repeat must use the V6 executable')
    if meta['rounds'] < 10 or len(meta['cpus']) < 2:
        raise ValueError('insufficient sampling')
    suite = Path(sys.path[0])
    if meta['runner'] != digest(suite / 'run.py') or meta['source'] != digest(suite / 'cases.lua'):
        raise ValueError('suite revision mismatch')


def main(root):
    meta, data = read(root)
    validate(meta)
    rng = random.Random(7001)
    n = meta['rounds']
    print('batch,pair,metric,point,low,high')
    for b in range(len(meta['cpus'])):
        draws = [rng.choices(range(n), k=n) for _ in range(10000)]
        for host, ref in [('V6', 'C'), ('V6r', 'V6'), ('V6', 'old')]:
            groups = {}
            for case, group in meta['cases'].items():
                if group != 'stress':
                    groups.setdefault(group, []).append([
                        data[b, i, case, host] / data[b, i, case, ref] for i in range(n)])
            for key, (point, low, high) in estimate(groups, draws).items():
                # Group rows are additive contributions to ln R, totals are ratios.
                print(f'{b},{host}/{ref},{key},{point:.8f},{low:.8f},{high:.8f}')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('root', type=Path)
    main(parser.parse_args().root)
