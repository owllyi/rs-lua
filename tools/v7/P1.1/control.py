"""Linux. Only run trusted local interpreters, Lua scripts and library fixtures."""
import csv
import hashlib
import os
import random
import resource
import subprocess
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / 'benchmarks/lua-suite'))
from report import read
from run import EXTRA, LIBS, digest, invoke


def cpu():
    usage = resource.getrusage(resource.RUSAGE_CHILDREN)
    return usage.ru_utime + usage.ru_stime


def main(trial, pack, bench, tests, c, v6, rust):
    hosts = {'C': c, 'V6': v6, 'Rust': rust}
    meta, _ = read(trial)
    for h, path in hosts.items():
        if digest(path) != meta['hosts'][h]:
            raise ValueError(h)
    fixtures = {}
    for name, pattern in (LIBS | EXTRA).items():
        path, = pack.glob(pattern)
        if digest(path) != meta['fixtures'][name]:
            raise ValueError(name)
        fixtures[name] = path
    with (trial / 'time.csv').open() as f:
        cases = {r['case']: (int(r['reps']), r['warm'], r['checksum'])
                 for r in csv.DictReader(f)}
    os.sched_setaffinity(0, {2})
    rng = random.Random(7101)
    out = csv.writer(sys.stdout)
    out.writerow(['suite', 'case', 'round', 'host', 'cpu', 'wall', 'checksum'])
    for i in range(5):
        for name in rng.sample(list(cases), len(cases)):
            reps, warm, checksum = cases[name]
            for h in rng.sample(list(hosts), 3):
                start = cpu()
                check, _, err = invoke(hosts[h], name, reps, fixtures.get(name))
                elapsed = cpu() - start
                if err or check != (warm, checksum) or elapsed <= 0:
                    raise ValueError((name, h, err, check))
                out.writerow(['local', name, i, h, elapsed, '', checksum])
        sys.stdout.flush()
    sources = sorted(tests.glob('*.lua'))
    scripts = sorted(bench.glob('*.lua'))
    if len(scripts) != 15 or len(sources) != 34:
        raise ValueError('unexpected input set')
    for script in scripts:
        args = [script] + (sources if script.stem == 'compile' else [])
        ref = None
        for i in range(6):
            for h in rng.sample(list(hosts), 3):
                start = time.perf_counter()
                p = subprocess.run([hosts[h], *args], capture_output=True, timeout=60,
                                   env={**os.environ, 'LC_ALL': 'C'})
                wall = time.perf_counter() - start
                if ref is None:
                    ref = p.stdout
                if p.returncode or p.stderr or p.stdout != ref:
                    raise ValueError((script, h, p.stderr[:200], p.stdout[:200], ref[:200]))
                out.writerow(['external', script.stem, i, h, '', wall,
                              hashlib.sha256(p.stdout).hexdigest()])
            sys.stdout.flush()


if __name__ == '__main__':
    main(*(Path(p).resolve() for p in sys.argv[1:]))
