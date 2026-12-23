"""Run V5 four-host comparisons on Linux from a verified LuaRocks fixture."""
import argparse
import csv
import os
from pathlib import Path
import random
import subprocess
import sys
import tempfile
import time

from runtime_matrix import ROOT
from v5_matrix_report import HOSTS, WORKLOADS

THIRD_PARTY = ROOT / "tests/thirdparty"
sys.path.insert(0, str(THIRD_PARTY))
from runner import restrict, setup


def pipelines(pack):
    patterns = dict(row.split()[:2] for row in (THIRD_PARTY / "cases").read_text().splitlines())
    source = (THIRD_PARTY / "pipeline.lua").read_text()
    suffix = """
work()
collectgarbage()
local sum=0
local begin=os.clock()
for i=1,25 do sum=sum+work() end
print(os.clock()-begin,sum)
"""
    previous = Path.cwd()
    try:
        os.chdir(pack)
        return {k: setup(k, patterns[k]) + ";" + source + suffix for k in WORKLOADS[-4:]}
    finally:
        os.chdir(previous)


def run(binary, case, scripts, directory):
    pipeline = case in scripts
    args = ["-e", scripts[case]] if pipeline else [ROOT / "tests/runtime_matrix.lua", case]
    with tempfile.TemporaryDirectory(dir=directory) as work:
        start = time.perf_counter()
        proc = subprocess.run(
            [binary, "-E", *args], cwd=work if pipeline else ROOT, env={"LC_ALL": "C"},
            stdin=subprocess.DEVNULL, capture_output=True, timeout=60,
            preexec_fn=restrict if pipeline else None, text=True)
        elapsed = time.perf_counter() - start
    if proc.returncode or proc.stderr:
        raise RuntimeError((binary, case, proc.returncode, proc.stderr))
    a, b = proc.stdout.split()
    result, seconds = (b, a) if pipeline else (a, b)
    return result, round(1000 * float(seconds), 3), round(1000 * elapsed, 3)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in HOSTS:
        parser.add_argument(name, type=Path)
    parser.add_argument("pack", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--cpu", required=True, type=int)
    args = parser.parse_args()
    os.sched_setaffinity(0, {args.cpu})
    binaries = {h: getattr(args, h).resolve(strict=True) for h in HOSTS}
    scripts = pipelines(args.pack)
    expected = {}
    args.output.mkdir(parents=True, exist_ok=True)
    for seed in (4201, 4202):
        rng = random.Random(seed)
        with (args.output / f"{seed}.csv").open("x", newline="") as stream:
            writer = csv.writer(stream, lineterminator="\n")
            writer.writerow(["case", "round", "host", "result", "cpu_ms", "wall_ms"])
            for i in range(12):
                for case in rng.sample(WORKLOADS, len(WORKLOADS)):
                    for h in rng.sample(HOSTS, len(HOSTS)):
                        result, cpu, wall = run(binaries[h], case, scripts, args.output)
                        if expected.setdefault(case, result) != result or not cpu > 0:
                            raise ValueError((case, h, result, cpu))
                        writer.writerow([case, i, h, result, cpu, wall])
                    stream.flush()


if __name__ == "__main__":
    main()
