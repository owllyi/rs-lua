"""Linux: python3 tools/native_workload.py "$LUA_SRC/lua" target/release/lua --cpu 1 --output data.jsonl

Build the candidate CLI with --release --no-default-features --features c-api. The script builds one
native-release host with rust-macros. Each sample starts a fresh process.
The clock covers batched Lua execution, coroutine transfers, aggregation and
checksum, excluding registration, input generation, validation and warmup.
The typed Rust paths own LuaBytes copies while the scoped Rust and C
callbacks borrow the input. Compare manual, macro and scoped to host_c
to isolate the binding paths inside the same host binary.
"""
import argparse
import hashlib
import json
import math
import os
from pathlib import Path
import statistics
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
ROLES = ("official_c", "cli_c", "host_c", "manual", "macro", "scoped")
RATIOS = (("manual", "host_c"), ("macro", "host_c"), ("macro", "manual"),
          ("scoped", "host_c"), ("scoped", "manual"), ("host_c", "cli_c"), ("cli_c", "official_c"))


def build(work):
    cargo = subprocess.check_output(
        ["cargo", "build", "--locked", "--offline", "--profile", "native-release",
         "--features", "rust-macros,c-api", "--lib", "--message-format=json-render-diagnostics"],
        cwd=ROOT, text=True)
    artifacts = {r["target"]["name"]: list(map(Path, r["filenames"]))
                 for r in map(json.loads, cargo.splitlines()) if r["reason"] == "compiler-artifact"}
    rlib = next(p for p in artifacts["rs_lua"] if p.suffix == ".rlib")
    macros = next(p for p in artifacts["rs_lua_rust_macros"] if p.suffix == ".so")
    subprocess.run(["rustc", "--edition=2024", "-Copt-level=3", "-Cpanic=unwind",
                    "-Ccodegen-units=1", "-Clink-arg=-Wl,--export-dynamic-symbol=lua*",
                    "--extern", f"rs_lua={rlib}", f"-Ldependency={macros.parent}",
                    ROOT / "tools/native_workload.rs", "-o", work / "host"], check=True)
    subprocess.run([os.getenv("CC", "cc"), "-O3", "-std=c11", "-Wall", "-Wextra",
                    "-Werror", "-I", ROOT / "src/c_api/include", "-shared", "-fPIC",
                    ROOT / "tests/c/native_workload.c", "-o", work / "module.so"], check=True)
    return rlib


def expected(batches):
    groups = [[] for _ in range(16)]
    for i in range(1, 257):
        groups[i % 16].extend((i * 3407 + j * 941 + i * j * 37) % 65536 - 32768
                              for j in range(1, 17 + i * 7 % 49))
    rows = [(i, sum(g), max(map(abs, g))) for i, g in enumerate(groups, 1)]
    digest = 0
    for _ in range(batches):
        for _, total, peak in rows:
            digest = (digest * 257 + total * 17 + peak) % 2147483647
    return digest, rows


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("official", type=Path)
    p.add_argument("candidate", type=Path)
    p.add_argument("--cpu", required=True, type=int)
    p.add_argument("--output", required=True, type=Path)
    p.add_argument("--pairs", default=6, type=int)
    p.add_argument("--batches", default=500, type=int)
    args = p.parse_args()
    if args.pairs < 1 or not 1 <= args.batches <= 100000:
        p.error("positive counts required, maximum 100000 batches")
    os.sched_setaffinity(0, {args.cpu})
    digest, rows = expected(args.batches)
    times = {k: [] for k in ROLES}
    paired = {f"{a}/{b}": [] for a, b in RATIOS}
    with tempfile.TemporaryDirectory() as tmp, args.output.open("x") as out:
        work = Path(tmp)
        rlib = build(work)
        script = ROOT / "tests/native_workload.lua"
        module = work / "module.so"
        binaries = dict(official_c=args.official.resolve(), cli_c=args.candidate.resolve(),
                        host=work / "host", module=module, rlib=rlib, script=script)

        def save(**row):
            print(json.dumps(row), file=out, flush=True)

        save(kind="config", cpu=args.cpu, pairs=args.pairs, batches=args.batches,
             rustc=subprocess.check_output(["rustc", "-V"], text=True).strip(),
             cc=subprocess.check_output([os.getenv("CC", "cc"), "--version"], text=True).splitlines()[0],
             frames=256 * args.batches, digest=digest, rows=rows,
             sha256={k: hashlib.sha256(v.read_bytes()).hexdigest() for k, v in binaries.items()})
        for pair in range(args.pairs):
            shift = pair % len(ROLES)
            order = ROLES[shift:] + ROLES[:shift]
            for reverse in (False, True):
                for role in (order[::-1] if reverse else order):
                    cmd = [binaries[role], "-E", script] if role in binaries else [work / "host"]
                    result = subprocess.run([*cmd, role, module, str(args.batches)],
                                            text=True, capture_output=True, timeout=120,
                                            env={"PATH": "/usr/bin:/bin", "LC_ALL": "C"})
                    if result.returncode or result.stderr:
                        raise RuntimeError(f"{role} exit {result.returncode}: {result.stderr}")
                    first, *lines = result.stdout.splitlines()
                    key, elapsed, value = first.split()
                    actual = [tuple(map(int, line.split())) for line in lines]
                    ns = int(elapsed)
                    if key != role or ns <= 0 or int(value) != digest or actual != rows:
                        raise ValueError(f"{role}: invalid result {result.stdout}")
                    save(kind="sample", pair=pair, reverse=reverse, role=role,
                         cpu_ns=ns, digest=int(value), rows=actual)
                    times[role].append(ns / (256 * args.batches))
            for a, b in RATIOS:
                paired[f"{a}/{b}"].append(math.sqrt(math.prod(
                    times[a][i] / times[b][i] for i in (-2, -1))))
        summary = dict(ns_per_frame={k: statistics.median(v) for k, v in times.items()},
                       paired_ratio={k: statistics.median(v) for k, v in paired.items()})
        save(kind="median", **summary)
        print(json.dumps(summary, indent=2))


if __name__ == "__main__":
    main()
