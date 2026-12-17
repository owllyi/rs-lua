"""Linux, Lua 5.5.1 default ABI. No independent Rust dynamic ABI is involved.

cargo build --locked --release --features c-api --bin lua
cargo build --locked --profile native-release --features rust-api,c-api --lib
python3 tests/native_cdylib/run.py "$LUA_SRC/lua" target/release/lua \
    target/native-release/librs_lua.rlib --cpu 1

Uses one Rust cdylib and one C control DSO throughout. Each host runs the same
Lua loop in alternating ABBA and BAAB order. Times include the loop, argument validation,
two returns and checksum. The ratio denominator is C in the same process.
"""
import argparse
import hashlib
import math
import os
from pathlib import Path
import statistics
import subprocess
import tempfile

HERE = Path(__file__).resolve().parent


def build(args, work):
    cc = [os.getenv("CC", "cc"), "-std=c11", "-Wall", "-Wextra", "-Werror",
          "-O3", "-fPIC", "-I", HERE.parents[1] / "src/c_api/include", HERE / "shim.c"]
    subprocess.run([*cc, "-shared", "-o", work / "limitc.so"], check=True)
    obj = work / "shim.o"
    subprocess.run([*cc, "-DRUST_MODULE", "-fvisibility=hidden", "-c", "-o", obj], check=True)
    rust = ["rustc", "--edition=2024", "-Copt-level=3", "-Ccodegen-units=1"]
    subprocess.run([*rust, "--crate-type=cdylib", "-Cpanic=abort", f"-Clink-arg={obj}",
                    HERE / "module.rs", "-o", work / "limitrust.so"], check=True)
    deps = [f"-Ldependency={args.deps}"] if args.deps else []
    subprocess.run([*rust, "-Cpanic=unwind", "-Clink-arg=-Wl,--export-dynamic-symbol=lua*",
                    "--extern", f"rs_lua={args.rlib}", *deps,
                    HERE / "host.rs", "-o", work / "host"], check=True)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("official", type=Path)
    p.add_argument("candidate", type=Path)
    p.add_argument("rlib", type=Path)
    p.add_argument("--deps", type=Path, help="proc-macro directory if built with rust-macros")
    p.add_argument("--cpu", type=int, default=min(os.sched_getaffinity(0)))
    p.add_argument("--pairs", type=int, default=5)
    p.add_argument("--calls", type=int, default=100000)
    args = p.parse_args()
    if args.pairs <= 0 or not 100 <= args.calls <= 10000000 or args.calls % 100:
        p.error("positive pairs and 100..10000000 calls in multiples of 100 required")
    os.sched_setaffinity(0, {args.cpu})
    print("cpu", args.cpu, flush=True)
    with tempfile.TemporaryDirectory() as tmp:
        work = Path(tmp)
        build(args, work)
        for file in [args.official, args.candidate, args.rlib, work / "host", work / "limitc.so", work / "limitrust.so"]:
            print(file, hashlib.sha256(file.read_bytes()).hexdigest())
        print("calls", args.calls, "host pair first_ns second_ns second_ns first_ns (odd starts C, even Rust)")
        for name, exe in [("official", args.official), ("cli", args.candidate), ("host", work / "host")]:
            cmd = [exe.resolve()]
            if name != "host":
                cmd += ["-E", HERE / "check.lua"]
            result = subprocess.run([*cmd, work, str(args.calls), str(args.pairs)],
                                    capture_output=True, timeout=120, text=True,
                                    env={"LC_ALL": "C", "PATH": "/usr/bin:/bin"})
            lines = result.stdout.splitlines()
            if result.returncode or result.stderr or len(lines) != args.pairs:
                raise RuntimeError((name, result.returncode, result.stderr, result.stdout))
            c, rust, ratios = [], [], []
            for i, line in enumerate(lines, 1):
                pair, c1, r1, r2, c2 = map(int, line.split())
                if i % 2 == 0:
                    c1, c2, r1, r2 = r1, r2, c1, c2
                if pair != i or min(c1, r1, r2, c2) <= 0:
                    raise ValueError(line)
                print(name, line)
                c.extend([c1, c2])
                rust.extend([r1, r2])
                ratios.append(math.sqrt(r1 * r2 / (c1 * c2)))
            print(name, "C and Rust ns/call", statistics.median(c) / args.calls,
                  statistics.median(rust) / args.calls, "Rust/C", statistics.median(ratios),
                  "range", min(ratios), max(ratios))


if __name__ == "__main__":
    main()
