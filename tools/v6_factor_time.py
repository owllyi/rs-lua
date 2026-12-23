"""Measure matched V6 ablations and compiler controls on the same bytecode."""
import argparse
import csv
import os
from pathlib import Path
import random
import subprocess
import sys
import tempfile

from base_ir import ROOT
from v6_chain_time import CLOCK
from v6_factor_report import CASES, GROUPS


def run(binary, chunk, case):
    route, target = case
    if route == 'depth':
        n = 80000
        args = [chunk, str(n)]
    else:
        n = 120000 if target == 'pause' else 600000
        args = ['-e', CLOCK, '-', chunk, str(n), route, target]
    proc = subprocess.run([binary, '-E', *args], stdin=subprocess.DEVNULL,
                          text=True, capture_output=True, check=True, timeout=60)
    if proc.stderr:
        raise RuntimeError(proc.stderr)
    if route == 'depth':
        seconds, result = proc.stdout.split()
        valid = int(result) == n*(n+1)
    else:
        result, calls, seconds = proc.stdout.split()
        valid = (int(result) == n*(n+1)//2 and int(calls) == (n if route == 'method' else 0))
    if not valid or not float(seconds) > 0:
        raise ValueError(proc.stdout)
    return n, seconds


def main():
    selector = argparse.ArgumentParser(add_help=False, allow_abbrev=False)
    selector.add_argument('--group', choices=GROUPS, default='factors')
    names, seeds, _ = GROUPS[selector.parse_known_args()[0].group]
    parser = argparse.ArgumentParser(description=__doc__, parents=[selector], allow_abbrev=False)
    parser.add_argument('luac', type=Path)
    parser.add_argument('--cpu', type=int, required=True)
    for name in names:
        parser.add_argument('--'+name, type=Path, required=True)
    args = parser.parse_args()
    os.sched_setaffinity(0, {args.cpu})
    with tempfile.TemporaryDirectory() as tmp:
        chunks = {}
        for key, name in [('depth', 'depth8'), ('chain', 'v6_chain')]:
            chunks[key] = Path(tmp)/(name+'.lc')
            subprocess.run([args.luac, '-o', chunks[key], ROOT/'tests'/(name+'.lua')], check=True)
        w = csv.writer(sys.stdout, lineterminator='\n')
        w.writerow(['seed','round','route','target','host','n','cpu_s'])
        for seed in seeds:
            rng = random.Random(seed)
            for i in range(12):
                for case in rng.sample(CASES, len(CASES)):
                    chunk = chunks['depth' if case[0]=='depth' else 'chain']
                    for name in rng.sample(names,len(names)):
                        w.writerow([seed,i,*case,name,*run(getattr(args,name), chunk,case)])
                sys.stdout.flush()


if __name__ == '__main__':
    main()
