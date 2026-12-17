"""Paired CPU measurements for a fixed set of reviewed Lua 5.5.1 tests.

cargo build --release --locked --no-default-features --features c-api --lib
python3 tools/measure_official.py "$LUA_SRC" "$LUA_TESTS" target/official-run
Use --pilot for a separate two-pair check and an estimate of full-run duration.
"""
import argparse
import csv
import datetime
import hashlib
import json
import math
import os
from pathlib import Path
import re
import statistics
import subprocess
import tempfile
import time

import official


# Fixed before the pilot. No selection, reordering, trimming or retry based
# on speed. Each script has one vote in the geometric mean of paired medians.
CASES = {
    "goto.lua": "control flow",
    "events.lua": "metatables",
    "pm.lua": "string patterns",
    "utf8.lua": "UTF-8",
    "tpack.lua": "binary packing",
    "vararg.lua": "varargs",
    "calls.lua": "function calls",
    "closure.lua": "closures and upvalues",
    "db.lua": "debug library",
    "gengc.lua": "generational GC",
    "gc.lua": "incremental GC",
    "coroutine.lua": "coroutines",
    "math.lua": "math and random distributions",
    "nextvar.lua": "tables and iteration",
}
EXCLUDED = {
    "verybig.lua": "temporary file generation and dofile",
    "attrib.lua": "native modules and filesystem changes",
    "code.lua": "project-supplied bytecode adapter",
    "bitwise.lua": "reads a helper from disk",
    "cstack.lua": "stack exhaustion and tracegc helper",
    "locals.lua": "tracegc helper and stack pressure",
    "literals.lua": "process locale",
    "strings.lua": "process locale",
    "sort.lua": "embedded timings and clock calls",
    "constructs.lua": "exhaustive source generation and recompilation",
    "big.lua": "generated source size stress test",
    "errors.lua": "diagnostic stress test",
}
CPU = 1
WARMUP = 2
PAIRS = 30
TARGET_NS = 20_000_000
MAX_STATES = 128
CFLAGS = ["-std=c11", "-Wall", "-Wextra", "-Werror", "-O2", "-DOFFICIAL_BENCH"]
LDLIBS = ["-Wl,--export-dynamic", "-ldl", "-lm", "-lpthread"]
HOST = official.ROOT / "tests/c/official.c"


def sha(data):
    return hashlib.sha256(data).hexdigest()


def build(work, tag, include, library):
    host = work / tag
    subprocess.run(["cc", *CFLAGS, "-I", include, HOST, library, *LDLIBS, "-o", host],
                   check=True)
    return host


def batch(host, name, source, states):
    p, reason = official.invoke(host, name, source, None, {}, states)
    if p is None:
        raise RuntimeError(f"{host.name} {name}: {reason}")
    clock = re.fullmatch(rb"cpu_ns ([1-9][0-9]*)\n", p.stderr)
    frames = p.stdout.split(b"\0")
    if p.returncode or not clock or len(frames) != states + 1 or frames[-1]:
        raise RuntimeError(f"{host.name} {name} exit {p.returncode}, "
                           f"{len(frames)-1}/{states} frames, stderr {p.stderr[:512]!r}")
    baseline = None
    variables = []
    for i, frame in enumerate(frames[:-1]):
        result = subprocess.CompletedProcess(p.args, 0, frame, b"")
        output, message = official.validate(name, result)
        if output is None:
            raise RuntimeError(f"{host.name} {name} state {i+1}: {message}")
        if baseline is not None and output != baseline:
            raise RuntimeError(f"{host.name} {name} state {i+1}: output changed")
        baseline = output
        if name in official.VARIABLE:
            # validate() has already checked each variable line exactly once.
            variables.append([re.search(pattern, frame, re.MULTILINE)[0].decode("ascii")
                              for pattern, _ in official.VARIABLE[name]])
    return int(clock[1]), baseline, json.dumps(variables, separators=(",", ":"))


def metrics(name, states, times):
    ratios = sorted(r / c for c, r in times)
    median = statistics.median(ratios)
    row = {"script": name, "pairs": len(times), "states_per_process": states}
    for engine, samples in zip(("c", "rust"), zip(*times)):
        q1, q2, q3 = statistics.quantiles([t / states for t in samples],
                                          n=4, method="inclusive")
        row.update({f"{engine}_ns_per_state_q1": q1, f"{engine}_ns_per_state_median": q2,
                    f"{engine}_ns_per_state_q3": q3})
    q1, _, q3 = statistics.quantiles(ratios, n=4, method="inclusive")
    row.update(ratio_min=ratios[0], ratio_q1=q1, ratio_median=median, ratio_q3=q3,
               ratio_max=ratios[-1], ratio_mad=statistics.median(abs(v - median) for v in ratios),
               ratio_order10=ratios[9] if len(times) == PAIRS else "",
               ratio_order21=ratios[20] if len(times) == PAIRS else "")
    return row


def measure(name, index, source, hosts, pairs, writer):
    reference = None

    def pair(phase, number, states):
        nonlocal reference, index
        order = ("c", "rs") if index % 2 == 0 else ("rs", "c")
        index += 1
        data = {k: batch(hosts[k], name, source, states) for k in order}
        c, output, c_fields = data["c"]
        rust, actual, r_fields = data["rs"]
        if actual != output or (reference is not None and output != reference):
            raise RuntimeError(f"{name} {phase} {number}: normalized output changed")
        reference = output
        writer.writerow([name, CPU, phase, number, "-".join(order), states,
                         c, rust, rust / c, sha(output), c_fields, r_fields])
        return c, rust

    # First-state cold costs can overestimate the steady per-state cost.
    # Allow one correction, then freeze the count before both warmup pairs.
    start = time.monotonic()
    states = 1
    for i in (1, 2):
        fast = min(pair("calibration", i, states))
        if fast >= TARGET_NS or states == MAX_STATES:
            break
        states = min(MAX_STATES, math.ceil(TARGET_NS * states / fast))
    calibrated = time.monotonic()
    for i in range(WARMUP):
        pair("warmup", i + 1, states)
    times = [pair("measure", i + 1, states) for i in range(pairs)]
    elapsed = time.monotonic() - calibrated
    forecast = calibrated - start + elapsed * (WARMUP + PAIRS) / (WARMUP + pairs)
    return metrics(name, states, times), forecast


def run(args, work):
    if CPU not in os.sched_getaffinity(0):
        raise RuntimeError(f"CPU {CPU} is unavailable")
    inputs = {}
    for name in CASES:
        if official.REVIEWED[name][1] != "suite" or name in official.DEPENDENCIES:
            raise ValueError(f"review the standalone input for {name}")
        inputs[name] = official.reviewed(args.tests, name)
    libs = {"c": args.src / "liblua.a", "rs": official.ROOT / "target/release/librs_lua.a"}
    hosts = {"c": build(work, "c", args.src, libs["c"]),
             "rs": build(work, "rs", official.ROOT / "src/c_api/include", libs["rs"])}
    os.sched_setaffinity(0, {CPU})
    if os.sched_getaffinity(0) != {CPU}:
        raise RuntimeError("CPU affinity check failed")
    pairs = 2 if args.pilot else PAIRS
    mode = "pilot" if args.pilot else "full"
    variable = sorted(CASES.keys() & official.VARIABLE.keys())
    manifest = {
        "mode": mode, "started_utc": datetime.datetime.now(datetime.timezone.utc).isoformat(),
        "clock": "CLOCK_PROCESS_CPUTIME_ID", "cpu": CPU, "machine": os.uname().machine,
        "kernel": os.uname().release, "warmup_pairs": WARMUP, "measured_pairs": pairs,
        "batch_target_ns": TARGET_NS, "max_states": MAX_STATES,
        "compiler": subprocess.check_output(["cc", "--version"], text=True).splitlines()[0],
        "cflags": CFLAGS, "ldlibs": LDLIBS,
        "script_sha256": {k: sha(v) for k, v in inputs.items()},
        "library_sha256": {k: sha(v.read_bytes()) for k, v in libs.items()},
        "host_sha256": {k: sha(v.read_bytes()) for k, v in hosts.items()},
        "tool_sha256": {f.name: sha(f.read_bytes())
                        for f in [HOST, Path(official.__file__), Path(__file__)]},
        "coverage": CASES, "randomized_scripts": variable, "excluded": EXCLUDED,
        "unclassified_suites": sorted(k for k, (_, t) in official.REVIEWED.items()
                                      if t == "suite" and k not in CASES and k not in EXCLUDED),
    }
    args.output.mkdir(parents=True, exist_ok=True)
    with (args.output / "manifest.json").open("x") as f:
        json.dump(manifest, f, indent=2)
        f.write("\n")
    forecast = 0
    ratios = {}
    print(f"{mode}: CPU {CPU}, {WARMUP} warmup and {pairs} measured pairs", flush=True)
    with (args.output / "samples.csv").open("x", newline="") as raw, \
         (args.output / "summary.csv").open("x", newline="") as summary:
        writer = csv.writer(raw, lineterminator="\n")
        writer.writerow(["script", "cpu", "phase", "pair", "order", "states",
                         "c_cpu_ns", "rust_cpu_ns", "rust_over_c", "normalized_sha256",
                         "c_variable_lines", "rust_variable_lines"])
        for index, (name, source) in enumerate(inputs.items()):
            row, estimate = measure(name, index, source, hosts, pairs, writer)
            raw.flush()
            forecast += estimate
            if not index:
                table = csv.DictWriter(summary, fieldnames=list(row), lineterminator="\n")
                table.writeheader()
            table.writerow(row)
            summary.flush()
            ratios[name] = row["ratio_median"]
            print(f"{name} x{row['states_per_process']} R/C {ratios[name]:.4f}, "
                  f"IQR [{row['ratio_q1']:.4f}, {row['ratio_q3']:.4f}]", flush=True)
    groups = {"all": list(CASES), "without_rng_reports": [k for k in CASES if k not in variable],
              "with_rng_reports": variable}
    means = {k: statistics.geometric_mean(ratios[name] for name in names)
             for k, names in groups.items() if names}
    result = {"mode": mode, "paired_median_geometric_means": means}
    if args.pilot:
        result["estimated_full_wall_seconds"] = round(forecast, 1)
    with (args.output / "aggregate.json").open("x") as f:
        json.dump(result, f, indent=2)
        f.write("\n")
    print(json.dumps(result))


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("src", type=Path, help="Lua 5.5.1 src with liblua.a")
    p.add_argument("tests", type=Path, help="Lua 5.5.1 tests")
    p.add_argument("output", type=Path, help="new results directory")
    p.add_argument("--pilot", action="store_true")
    args = p.parse_args()
    with tempfile.TemporaryDirectory(dir=official.ROOT / "target") as tmp:
        run(args, Path(tmp))


if __name__ == "__main__":
    main()
