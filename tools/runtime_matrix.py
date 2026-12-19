"""Rotate execution order and validate each result against stock Lua."""
import argparse
import csv
from pathlib import Path
import random
import statistics
import subprocess

ROOT = Path(__file__).resolve().parents[1]
CASES = ('p01', 'p04', 'p05', 'p06', 'p07', 'gc_inc', 'gc_gen', 'coroutine')
EXTRA_CASES = ('list8', 'list32', 'list_mixed', 'byte_sets', 'bit_chain', 'extra_args', 'field_calls', 'accessors', 'call_results', 'branches',
               'stack_windows', 'nil1', 'nil8', 'nil64', 'nil128', 'entry1', 'entry8', 'entry64', 'entry128', 'leaf_results', 'index_calls',
               'field_read', 'field_write', 'field_inline', 'co_empty', 'co_wrapped', 'reserve_record', 'mixed_alloc', 'capture_range', 'gc_pairs', 'gc_mixed', 'co_transfer', 'co_batch', 'byte_slices', 'bound_slices', 'short_scans', 'short_while', 'tail_switch', 'space_runs', 'range_scan')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('reference', type=Path)
    parser.add_argument('baseline', type=Path)
    parser.add_argument('output', type=Path)
    parser.add_argument('--candidate', type=Path, default=ROOT / 'target/release/lua')
    parser.add_argument('--rounds', type=int, default=12)
    parser.add_argument('--cases', nargs='+', choices=CASES + EXTRA_CASES, default=CASES)
    parser.add_argument('--seed', type=int, help='shuffle the three hosts reproducibly each round')
    args = parser.parse_args()
    if args.rounds < 1:
        parser.error('--rounds must be positive')
    rng = random.Random(args.seed) if args.seed is not None else None
    hosts = [('c', args.reference.resolve()), ('before', args.baseline.resolve()),
             ('after', args.candidate.resolve())]
    with args.output.open('x', newline='') as out:
        writer = csv.writer(out, lineterminator='\n')
        writer.writerow(['case', 'round', 'host', 'result', 'cpu_ms'])
        for case in args.cases:
            samples = {name: [] for name, _ in hosts}
            expected = None
            for i in range(args.rounds):
                order = hosts[i % 3:] + hosts[:i % 3]
                order = rng.sample(hosts, len(hosts)) if rng else order[::1 if i % 2 == 0 else -1]
                for name, binary in order:
                    value, seconds = subprocess.check_output(
                        [binary, '-E', 'tests/runtime_matrix.lua', case],
                        cwd=ROOT, timeout=60, text=True).split()
                    if expected is None:
                        expected = value
                    if value != expected:
                        raise ValueError((case, name, value, expected))
                    ms = round(float(seconds) * 1000, 3)
                    samples[name].append(ms)
                    writer.writerow([case, i, name, value, ms])
            c, before, after = [statistics.median(v) for v in samples.values()]
            print(case, round(c, 3), round(before, 3), round(after, 3),
                  round(after/c, 3), flush=True)


if __name__ == '__main__':
    main()
