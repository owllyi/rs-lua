"""Run identical official bytecode across builds, or measure differential Ir."""
import argparse
import csv
import math
import os
from pathlib import Path
import random
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
# Source literal, two profiling limits, expected result of the unmodified case.
CASES = {
    "p01": ("20000000", 1000, 51000, 200000010000000),
    "p04": ("5000000", 1000, 51000, 12500002500000.5),
    "p06": ("1,60", 1, 4, 32213237760),
}


def profile(work, writer, luac, hosts, wrapper):
    writer.writerow(["case", "host", "short_ir", "long_ir", "extra_iterations", "ir_per_iteration"])
    for case, (token, start, stop, _) in CASES.items():
        src = (ROOT / "tests/lua" / f"{case}.lua").read_text()
        if src.count(token) != 1:
            raise ValueError(f"{case}: source has changed")
        unit = 32768 if case == "p06" else 1
        for n in (start, stop):
            body = src.replace(token, ("1," if unit > 1 else "") + str(n))
            subprocess.run([luac, "-o", work / f"{case}-{n}.lc", "-"],
                           input=body.encode(), check=True)
        for name, host in hosts.items():
            costs = []
            for n in (start, stop):
                script = f'local f=assert(loadfile("{case}-{n}.lc"));collectgarbage("collect");print(f())'
                out = work / "loop.out"
                out.unlink(missing_ok=True)
                value = subprocess.check_output(
                    ["bash", wrapper, out, host, "-E", "-e", script], cwd=work, timeout=120)
                expected = (n * unit * (unit + 1) // 2 if unit > 1 else
                            n * (n + 1) // 2 + (0.5 if case == "p04" else 0))
                lines = out.read_text().splitlines()
                if float(value) != expected or "events: Ir" not in lines:
                    raise ValueError((case, name, n, value))
                total, = [int(line.split()[1]) for line in lines if line.startswith("totals:")]
                costs.append(total)
            count = (stop - start) * unit
            writer.writerow([case, name, *costs, count, round((costs[1] - costs[0]) / count, 3)])


def timing(work, writer, luac, hosts, cpu):
    os.sched_setaffinity(0, {cpu})
    for case in CASES:
        subprocess.run([luac, "-o", work / f"{case}.lc", f"tests/lua/{case}.lua"],
                       cwd=ROOT, check=True)
    writer.writerow(["seed", "case", "round", "host", "result", "cpu_s"])
    for seed in (6501, 6502):
        rng = random.Random(seed)
        for case, (_, _, _, expected) in CASES.items():
            script = (f'local f=assert(loadfile("{case}.lc")); collectgarbage("collect"); '
                      'local t=os.clock(); local r=f(); print(os.clock()-t,r)')
            for i in range(12):
                for name in rng.sample(list(hosts), len(hosts)):
                    result = subprocess.check_output(
                        [hosts[name], "-E", "-e", script], cwd=work, timeout=60, text=True)
                    elapsed, value = result.split()
                    seconds = float(elapsed)
                    if float(value) != expected or not (math.isfinite(seconds) and seconds > 0):
                        raise ValueError((case, name, result))
                    writer.writerow([seed, case, i, name, value, seconds])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("luac", type=Path)
    parser.add_argument("builds", nargs="+", metavar="NAME=BINARY")
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--cpu", type=int)
    mode.add_argument("--wrapper", type=Path)
    args = parser.parse_args()
    hosts = {}
    for build in args.builds:
        name, _, binary = build.partition("=")
        if not name or not binary or name in hosts:
            parser.error("Each build must have a unique name and a binary")
        hosts[name] = Path(binary).resolve(strict=True)
    writer = csv.writer(sys.stdout, lineterminator="\n")
    with tempfile.TemporaryDirectory() as temp:
        if args.wrapper:
            profile(Path(temp), writer, args.luac.resolve(), hosts, args.wrapper.resolve())
        else:
            timing(Path(temp), writer, args.luac.resolve(), hosts, args.cpu)


if __name__ == "__main__":
    main()
