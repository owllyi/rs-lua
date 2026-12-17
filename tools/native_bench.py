"""Linux Lua/native boundary benchmark, with a separate Rust GlobalAlloc pass.

Use an optimized rs_lua rlib built with --profile native-release --features rust-api,c-api
and an upstream Lua 5.5.1 src directory containing liblua.a. Example:
python3 tools/native_bench.py "$LUA_SRC" target/native-release/librs_lua.rlib \
    --cpu 4 --output native.jsonl

The same VM runs all three callbacks. Host calls use the same Lua source,
one protected entry per iteration, and separately initialized states. The
Rust API owns returned strings and roots tables; C can borrow stack values.
All numbers include the caller loop, result handling and VM work. The
reference timings are independent absolute measurements, not the baseline
for native binding ratios. VM net bytes are not allocation counts.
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
CASES = {
    "empty": ("f();s=s+1", "return"),
    "integer": ("s=s+f(i)", "local x=...; return x+1"),
    "multi": ("local a,b,c=f(i);s=s+a+b+c", "local x=...;return x,x+1,x+2"),
    "text": ("s=s+#f('hello native')", "return ..."),
    "table": ("if f(t)==t then s=s+1 end", "return ..."),
}
ROLES = ("rs_c_cb", "typed", "raw", "rs_c_host", "rust_host", "scoped_host")
REF = ("official_cb", "official_host")
MEMBERS = ("cached", "get_call", "call_function", "get_method", "call_method")
MEMBER_RATIOS = (("call_function", "get_call"), ("call_method", "get_method"))
RATIOS = (("typed", "rs_c_cb"), ("raw", "rs_c_cb"), ("rust_host", "rs_c_host"),
          ("scoped_host", "rs_c_host"))


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def build(work, args):
    c = ROOT / "tests/c/native_bench.c"
    flags = [os.getenv("CC", "cc"), "-std=c11", "-O3", "-Wall", "-Wextra", "-Werror"]
    inc = ["-I", ROOT / "src/c_api/include"]
    export = "-Wl,--export-dynamic-symbol=lua*"
    subprocess.run([*flags, *inc, "-DMODULE", "-fPIC", "-shared", c, "-o", work / "bench.so"], check=True)
    subprocess.run([*flags, *inc, "-c", c, "-o", work / "host.o"], check=True)
    subprocess.run([*flags, "-I", args.src, "-DOFFICIAL", c, args.src / "liblua.a",
                    export, "-ldl", "-lm", "-o", work / "official"], check=True)
    for name, extra in (("timed", []), ("meter", ["--cfg", "allocation_pass"])):
        subprocess.run(["rustc", "--edition=2024", "-Copt-level=3", "-Cpanic=unwind",
                        "-Ccodegen-units=1", *extra, "--extern", f"rs_lua={args.rlib}",
                        f"-Clink-arg={work / 'host.o'}", f"-Clink-arg={export}",
                        ROOT / "tools/native_bench.rs", "-o", work / name], check=True)


def execute(work, args, index, exe, reverse):
    n = args.calls
    cmd = [work / exe, str(index), str(n), str(args.warm)]
    if index == len(CASES):
        case, roles = "members", MEMBERS
        expected = n * (n + 3) // 2
    else:
        case = tuple(CASES)[index]
        roles = REF if exe == "official" else ROLES
        body, source = CASES[case]
        runner = "local f,n,t=...;local s=0;for i=1,n do " + body + " end;return s"
        expected = {"integer": n * (n + 3) // 2, "multi": 3 * n * (n + 3) // 2,
                    "text": 12 * n}.get(case, n)
        cmd.extend((runner, source, work / "bench.so"))
    data = subprocess.check_output([*cmd, str(int(reverse))], timeout=90, text=True)
    values, allocations = {}, {}
    for line in data.splitlines():
        key, *fields = line.split()
        if key == "alloc":
            role, a, r, live = fields
            if role in allocations:
                raise ValueError(line)
            allocations[role] = dict(alloc=int(a), realloc=int(r), rust_net=int(live))
        else:
            ns, total, net = map(int, fields)
            if total != expected or ns <= 0 or key in values:
                raise ValueError(f"{case} {exe} invalid sample: {line}")
            values[key] = dict(cpu_ns=ns, checksum=total, vm_net=net)
    if set(values) != set(roles):
        raise ValueError(f"incomplete {exe} results {data}")
    if set(allocations) != set(roles if exe == "meter" else ()):
        raise ValueError(f"incomplete {exe} allocation counters {data}")
    for role, counts in allocations.items():
        values[role].update(counts)
    return values


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("src", type=Path)
    p.add_argument("rlib", type=Path)
    p.add_argument("--cpu", type=int, required=True)
    p.add_argument("--output", type=Path, required=True)
    p.add_argument("--calls", type=int, default=100_000)
    p.add_argument("--warm", type=int, default=5_000)
    p.add_argument("--pairs", type=int, default=5)
    args = p.parse_args()
    if not (1 <= args.calls <= 10_000_000 and 1 <= args.warm <= 10_000_000 and args.pairs > 0):
        p.error("positive counts required, at most 10M calls per batch")
    os.sched_setaffinity(0, {args.cpu})
    failed = []
    with tempfile.TemporaryDirectory() as tmp, args.output.open("x", encoding="utf-8") as out:
        work = Path(tmp)
        build(work, args)

        def save(**row):
            print(json.dumps(row, sort_keys=True), file=out, flush=True)

        save(kind="config", calls=args.calls, warm=args.warm, pairs=args.pairs,
             cpu=args.cpu, rustc=subprocess.check_output(["rustc", "-V"], text=True).strip(),
             cc=subprocess.check_output([os.getenv("CC", "cc"), "--version"], text=True).splitlines()[0],
             rlib=digest(args.rlib), liblua=digest(args.src / "liblua.a"),
             module=digest(work / "bench.so"))
        print("ns/call", *ROLES, "| absolute", *REF, "| typed/C raw/C rust_host/C scoped_host/C")
        cases = (*CASES, "members")
        times = {c: {key: [] for key in (MEMBERS if c == "members" else (*ROLES, *REF))}
                 for c in cases}
        paired = {c: {a: [] for a, _ in (MEMBER_RATIOS if c == "members" else RATIOS)}
                  for c in cases}
        # Rotate workloads so a single noisy interval cannot dominate one case.
        for pair in range(args.pairs):
            for offset in range(len(cases)):
                i = (pair + offset) % len(cases)
                case = cases[i]
                programs = ("timed",) if case == "members" else ("official", "timed")
                samples, ratios = times[case], paired[case]
                for reverse in (False, True):
                    for exe in (programs[::-1] if reverse else programs):
                        results = execute(work, args, i, exe, reverse)
                        for role, row in results.items():
                            samples[role].append(row["cpu_ns"] / args.calls)
                            save(kind="timing", case=case, pair=pair, reverse=reverse, role=role, **row)
                for a, b in (MEMBER_RATIOS if case == "members" else RATIOS):
                    ratios[a].append(math.sqrt(math.prod(
                        samples[a][j] / samples[b][j] for j in (-2, -1))))
        for i, case in enumerate(cases):
            roles = MEMBERS if case == "members" else ROLES
            if case == "members":
                print("ns/call", *MEMBERS, "| | direct/get_call method/get_method")
            samples, ratios = times[case], paired[case]
            med = [statistics.median(v) for v in samples.values()]
            relative = [statistics.median(v) for v in ratios.values()]
            save(kind="median", case=case, ns=dict(zip(samples, med)), ratios=dict(zip(ratios, relative)))
            print(case, *(f"{x:.2f}" for x in med[:len(roles)]), "|", *(f"{x:.2f}" for x in med[len(roles):]),
                  "|", *(f"{x:.3f}" for x in relative), flush=True)
            for reverse in (False, True):
                results = execute(work, args, i, "meter", reverse)
                for role, row in results.items():
                    save(kind="allocation", case=case, reverse=reverse, role=role, **row)
                    if (row["rust_net"] or row["vm_net"] or
                            ((i < 3 or role in ("raw", "scoped_host", "rs_c_cb", "rs_c_host",
                                                "cached", "call_function", "call_method"))
                             and (row["alloc"] or row["realloc"]))):
                        failed.append((case, reverse, role, row))
                print("  alloc/realloc/Rust net/VM net", "reverse" if reverse else "forward",
                      *("/".join(str(results[r][k]) for k in ("alloc", "realloc", "rust_net", "vm_net"))
                        for r in roles))
    if failed:
        raise SystemExit(f"unexpected allocation or retained bytes after warmup: {failed}")
    print("Numeric, scoped and direct member loops had no Rust heap allocations after warmup.")


if __name__ == "__main__":
    main()
