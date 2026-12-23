"""Measure marginal instructions per non-tail Lua call on shared bytecode."""
import argparse
import hashlib
from pathlib import Path
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]


def digest(file):
    return hashlib.sha256(file.read_bytes()).hexdigest()


def measure(runner, host, chunk, count, output):
    proc = subprocess.run([*runner, host, '-E', chunk, str(count)],
                          capture_output=True, text=True, timeout=120)
    if proc.returncode:
        raise RuntimeError(proc.stderr)
    elapsed, result = proc.stdout.split()
    if int(result) != count * (count + 1) or float(elapsed) < 0:
        raise ValueError(proc.stdout)
    lines = output.read_text().splitlines()
    if 'events: Ir' not in lines:
        raise ValueError('Expected Callgrind Ir only')
    total, = [int(line.split()[1]) for line in lines if line.startswith('totals:')]
    return total


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('luac', type=Path)
    parser.add_argument('hosts', type=Path, nargs='+')
    parser.add_argument('--wrapper', type=Path, help='Bash wrapper taking output path then host and arguments')
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        out = root / 'counts'
        runner = ["bash", args.wrapper.resolve(), str(out)] if args.wrapper else [
            'valgrind', '--tool=callgrind', '--dump-instr=yes',
            '--compress-pos=no', '--compress-strings=no',
            '--callgrind-out-file=' + str(out)]
        print('luac', digest(args.luac))
        for depth in (4, 8):
            chunk = root / f'depth{depth}.lc'
            subprocess.run([args.luac.resolve(), '-o', chunk, f'depth{depth}.lua'],
                           cwd=ROOT / 'tests', check=True)
            print(chunk.name, digest(chunk))
        for host in args.hosts:
            print('host', host.name, digest(host), flush=True)
            for batch in (1, 2):
                counts = {}
                for depth in (4, 8):
                    for n in (1000, 11000):
                        chunk = root / f'depth{depth}.lc'
                        counts[depth, n] = measure(runner, host.resolve(), chunk, n, out)
                marginal = ((counts[8, 11000] - counts[8, 1000])
                            - (counts[4, 11000] - counts[4, 1000])) / 40000
                print('batch', batch, counts, 'Ir/layer', marginal, flush=True)


if __name__ == '__main__':
    main()
