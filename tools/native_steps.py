"""Pair C and Rust resumptions using the same counter on Linux.

The first two runs use bench_y mode 0 and the same C host source. The
last three use one Rust host executable and change only the callback. The
checksum and sequence of suspensions and final return agree across hosts.
"""
import argparse
import csv
import itertools
import os
from pathlib import Path
import statistics
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]


def build(work, args):
    here = ROOT / "tests/c"
    cc = [os.environ.get("CC", "cc"), "-O2", "-std=c11", "-Wall", "-Wextra", "-Werror"]
    local = ROOT / "src/c_api/include"
    for name, inc, lib in (("official", args.src, args.src / "liblua.a"),
                           ("c_host", local, args.archive)):
        subprocess.run([*cc, "-I", inc, here / "bench_y.c", lib, "-ldl", "-lm",
                        "-lpthread", "-Wl,--export-dynamic", "-o", work / name], check=True)
    subprocess.run([*cc, "-I", local, "-DMODULE", "-shared", "-fPIC",
                    here / "native_bench.c", "-o", work / "steps.so"], check=True)
    subprocess.run(["rustc", "--edition=2024", "-Copt-level=3", "-Cpanic=unwind",
                    "-Ccodegen-units=1", "--extern", f"rs_lua={args.rlib}",
                    "-Clink-arg=-Wl,--export-dynamic-symbol=lua*",
                    ROOT / "tools/native_steps.rs", "-o", work / "rust"], check=True)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("src", type=Path, help="built Lua 5.5.1 src")
    p.add_argument("output", type=Path)
    p.add_argument("--archive", type=Path, default=ROOT / "target/release/librs_lua.a")
    p.add_argument("--rlib", type=Path, default=ROOT / "target/native-release/librs_lua.rlib")
    p.add_argument("--cpu", type=int, default=min(os.sched_getaffinity(0)))
    p.add_argument("--calls", type=int, default=400000)
    p.add_argument("--repeats", type=int, default=1, help="blocks of all 120 orders")
    args = p.parse_args()
    if not 1 <= args.calls <= 10_000_000 or args.repeats < 1:
        p.error("invalid number of calls or repeats")
    os.sched_setaffinity(0, {args.cpu})
    n = args.calls
    with tempfile.TemporaryDirectory() as tmp:
        w = Path(tmp)
        build(w, args)
        commands = {
            "official": [w / "official", "0", str(n)],
            "c_host": [w / "c_host", "0", str(n)],
            "module": [w / "rust", "module", str(n), w / "steps.so"],
            "native": [w / "rust", "native", str(n), w / "steps.so"],
            "repeated": [w / "rust", "repeated", str(n), w / "steps.so"],
        }
        samples = []
        with args.output.open("x", newline="") as out:
            writer = csv.writer(out, lineterminator="\n")
            writer.writerow(["cpu", "round", "calls", "checksum", "order", *commands])
            for i, order in enumerate([tuple(commands)] + list(itertools.permutations(commands)) * args.repeats):
                row = {}
                for version in order:
                    value, ns = map(int, subprocess.check_output(commands[version], timeout=90).split())
                    if value != n * (n + 1) // 2 or ns <= 0:
                        raise ValueError((version, value, ns))
                    row[version] = ns
                if i:
                    writer.writerow([args.cpu, i, n, value, "+".join(order), *(row[k] for k in commands)])
                    samples.append(row)
                    out.flush()
        for name in commands:
            print(name, round(statistics.median(r[name] / n for r in samples), 2), "ns")
        for a, b in (("c_host", "official"), ("module", "c_host"),
                     ("native", "module"), ("native", "official"),
                     ("repeated", "native"), ("repeated", "official")):
            print(f"{a}/{b}", round(statistics.median(r[a] / r[b] for r in samples), 4))


if __name__ == "__main__":
    main()
