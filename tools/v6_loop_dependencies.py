"""Separate the loop-carried accumulator from dispatch, with identical official bytecode."""
import argparse
import csv
import math
import os
from pathlib import Path
import random
import subprocess
import sys
import tempfile

CASES = ("int_chain", "int_split", "float_chain", "float_split")
SEEDS = (6701, 6702)
ROUNDS = 12
N = 4_000_000

# Both functions retain the same parameters and registers. ADD and its skipped MMBIN operand change together.
BODY = """local x, y, n = ...
for i = 1, n do
    x = SOURCE + i
end
return x
"""
DRIVER = """
local chain, split = assert(loadfile('chain.lc')), assert(loadfile('split.lc'))
local n = tonumber(arg[1])
for j = 2, #arg do
    local name = arg[j]
    local start = name:match('^int') and 0 or 0.5
    local linked = name:match('chain$')
    local fn = linked and chain or split
    assert(fn(start, start, 1000) == start + (linked and 500500 or 1000))
    collectgarbage('collect')
    local t = os.clock()
    local value = fn(start, start, n)
    local dt = os.clock() - t
    assert(math.type(value) == math.type(start))
    print(name, dt, math.tointeger(2 * value))
end
"""


def compile_pair(luac, work):
    listings = []
    for mode, source in (("chain", "x"), ("split", "y")):
        chunk = work / (mode + ".lc")
        subprocess.run([luac, "-s", "-o", chunk, "-"], check=True,
                       input=BODY.replace("SOURCE", source), text=True)
        lines = subprocess.check_output([luac, "-l", "-p", chunk], text=True).splitlines()
        ops = [line.split(";")[0].split()[2:] for line in lines if line.startswith("\t")]
        if [op[0] for op in ops].count("ADD") != 1:
            raise ValueError(lines)
        listings.append(ops)
    differences = [(x,y) for x,y in zip(*listings, strict=True) if x != y]
    if differences != [(["ADD", "0", "0", "5"], ["ADD", "0", "1", "5"]),
                       (["MMBIN", "0", "5", "6"], ["MMBIN", "1", "5", "6"])]:
        raise ValueError(f"Unexpected change in instruction streams: {differences}")


def run(luac, hosts, work, writer, seeds):
    compile_pair(luac, work)
    writer.writerow(["seed", "round", "host", "order", "case", "n", "cpu_s", "twice_result"])
    for seed in seeds:
        rng = random.Random(seed)
        for i in range(ROUNDS):
            order = rng.sample(CASES, len(CASES))
            for name in rng.sample(list(hosts), len(hosts)):
                output = subprocess.run([hosts[name], "-E", "-e", DRIVER, "-", str(N), *order],
                                        cwd=work, stdin=subprocess.DEVNULL, capture_output=True,
                                        text=True, check=True, timeout=30)
                if output.stderr:
                    raise ValueError(output.stderr)
                for j, pair in enumerate(zip(order, output.stdout.splitlines(), strict=True)):
                    case, line = pair
                    label, seconds, result = line.split()
                    expected = (N*(N+1) if case.endswith("chain") else 2*N) + case.startswith("float")
                    if label != case or int(result) != expected or not 0 < float(seconds) < math.inf:
                        raise ValueError((name, case, line))
                    writer.writerow([seed, i, name, j, case, N, seconds, result])
            sys.stdout.flush()


if __name__ == "__main__":
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("luac", type=Path)
    ap.add_argument("builds", nargs="+", metavar="NAME=BINARY")
    ap.add_argument("--cpu", type=int, required=True)
    ap.add_argument("--replicate", action="store_true")
    args = ap.parse_args()
    hosts = {}
    for build in args.builds:
        name, _, path = build.partition("=")
        if not name or not path or name in hosts:
            ap.error("Every build must have a unique name and a binary")
        hosts[name] = Path(path).resolve(strict=True)
    os.sched_setaffinity(0, {args.cpu})
    with tempfile.TemporaryDirectory() as tmp:
        run(args.luac.resolve(), hosts, Path(tmp), csv.writer(sys.stdout, lineterminator="\n"),
            (6703, 6704) if args.replicate else SEEDS)
