"""Cross-check a complete project suite, using the P0 statistics and fixed roles."""
import csv
import random
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'P0'))
from intervals import estimate, read, validate


def main(root):
    meta, data = read(root)
    validate(meta)
    n = meta['rounds']
    rng = random.Random(7001)
    out = csv.writer(sys.stdout)
    out.writerow(['batch', 'pair', 'metric', 'point', 'low', 'high'])
    for b in range(len(meta['cpus'])):
        draws = [rng.choices(range(n), k=n) for _ in range(10000)]
        for host, ref in [('V6', 'C'), ('Rust', 'C'), ('V6', 'Rust'),
                          ('V6r', 'V6'), ('V6', 'old')]:
            groups = {}
            for case, group in meta['cases'].items():
                if group != 'stress':
                    groups.setdefault(group, []).append([
                        data[b, i, case, host] / data[b, i, case, ref] for i in range(n)])
            for key, values in estimate(groups, draws).items():
                # Group results are contributions to log R, as in P0.
                out.writerow([b, host + '/' + ref, key, *values])


if __name__ == '__main__':
    main(Path(sys.argv[1]))
