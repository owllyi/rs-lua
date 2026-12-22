"""Check complete, paired runtime_matrix and bench.py --pipeline runs."""
import argparse
import csv
import math
import re
from pathlib import Path
from statistics import median

from runtime_matrix import CASES, EXTRA_CASES

PACKAGES = ("dkjson", "json.lua", "lunajson", "lua-cjson")
HOSTS = ("c", "before", "after")
TARGET = 1.10
PLAN_TARGET = 1.05
LIMIT = 1.05


def read_samples(path, pipeline, *, runtime_cases=CASES):
    cases = [p + "/pipeline" for p in PACKAGES] if pipeline else runtime_cases
    rounds = range(1, 13) if pipeline else range(12)
    samples = {case: {i: {} for i in rounds} for case in cases}
    checks = {}
    with path.open(newline="") as source:
        reader = csv.DictReader(source)
        metadata = {"seed", "bytes", "payload_sha256"}
        fields = set(reader.fieldnames or ())
        seeded = pipeline and not metadata.isdisjoint(fields)
        if seeded and not metadata <= fields:
            raise ValueError("incomplete seeded benchmark header")
        for row in reader:
            if seeded:
                expected = ((int(row["round"]) - 1) * 0x9e3779b9) & 0xffffffff
                if (row["seed"] != str(expected) or int(row["bytes"] or 0) <= 0 or
                        not re.fullmatch("[0-9a-f]{64}", row["payload_sha256"] or "")):
                    raise ValueError(f"invalid seeded benchmark sample: {row}")
            case = row["package" if pipeline else "case"]
            value = row["checksum" if pipeline else "result"]
            if not value or checks.setdefault(case, value) != value:
                raise ValueError(f"{case}: inconsistent output")
            slot = samples[case][int(row["round"])]
            for host in HOSTS if pipeline else [row["host"]]:
                ms = float(row[host]) * 1000 if pipeline else float(row["cpu_ms"])
                if host not in HOSTS or host in slot or not math.isfinite(ms) or ms <= 0:
                    raise ValueError(f"Invalid sample: {row}")
                slot[host] = ms
    for case, rows in samples.items():
        if any(len(row) != 3 for row in rows.values()):
            raise ValueError(f"{case}: incomplete run")
        yield case, list(rows.values())


def summarize(rows):
    times = [median(row[h] for row in rows) for h in HOSTS]
    pairs = [row["after"] / row["before"] for row in rows]
    relative = median(pairs)
    vs_c = median(row["after"] / row["c"] for row in rows)
    slow = sum(r > LIMIT for r in pairs)
    return times, vs_c, relative, slow, slow >= 10


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("runtime", type=Path)
    parser.add_argument("pipeline", type=Path)
    strict = parser.add_mutually_exclusive_group()
    strict.add_argument("--require-plan-target", action="store_true",
                        help="also fail any case above 1.05 times reference CPU time")
    strict.add_argument("--require-c-target", action="store_true",
                        help="also fail any case above 1.10 times reference CPU time")
    parser.add_argument("--extra", type=Path, help="additional runtime matrix CSV")
    parser.add_argument("--extra-cases", nargs="+", choices=EXTRA_CASES)
    args = parser.parse_args(argv)
    if bool(args.extra) != bool(args.extra_cases):
        parser.error("--extra and --extra-cases must be supplied together")
    print("### CPU time (ms), medians and paired ratios")
    print("Regression if at least 10 of 12 paired rounds exceed 1.05× before. "
          "The 1.10× and 1.05× C targets are tracked separately.\n")
    threshold = PLAN_TARGET if args.require_plan_target else TARGET if args.require_c_target else None
    if threshold is not None:
        print(f"Strict mode requires ≤{threshold:.2f}× C and the regression check.\n")
    print("| Case | C | Before | Rust | Rust/C | ≤1.10 | ≤1.05 | Rust/before | Slow | Gate |")
    print("|---|---:|---:|---:|---:|---|---|---:|---:|---|")
    failed = False
    runs = [read_samples(args.runtime, False), read_samples(args.pipeline, True)]
    if args.extra:
        runs.append(read_samples(args.extra, False, runtime_cases=args.extra_cases))
    for run in runs:
        for case, rows in run:
            (c, old, new), ratio, relative, slow, regression = summarize(rows)
            rejected = regression or (threshold is not None and ratio > threshold)
            failed |= rejected
            print(f"| {case} | {c:.3f} | {old:.3f} | {new:.3f} | {ratio:.4f} "
                  f"| {'yes' if ratio <= TARGET else 'no'} | {'yes' if ratio <= PLAN_TARGET else 'no'} | {relative:.4f} "
                  f"| {slow}/12 | {'FAIL' if rejected else 'pass'} |")
    return int(failed)


if __name__ == "__main__":
    raise SystemExit(main())
