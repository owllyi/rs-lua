"""Paired attribution probes. Use only trusted local binaries and verified fixtures."""
import csv
import os
from pathlib import Path
import random
import sys

from v5_matrix import pipelines, run


def variants(source):
    yield "original", source
    start = source.index("local function produce()")
    end = source.index("  local rows = {}", start)
    loop = source[source.index("  for i,wire", start):source.index("\nend", start)]
    direct = source[:start] + "local function work()\n  local totals = {}\n" + loop.replace(
        "coroutine.yield(row.key, row.amount)",
        "totals[row.key] = (totals[row.key] or 0) + row.amount"
    ) + "\n" + source[end:]
    yield "direct", direct
    for label, body in [("reuse", source), ("both", direct)]:
        assert body.count("local row = m.decode(wire)") == 1
        yield label, body.replace("local events = {}", "local events,decoded = {},{}").replace(
            "events[i] = m.encode(item)", "events[i] = m.encode(item); decoded[i]=m.decode(events[i])"
        ).replace("local row = m.decode(wire)", "local row = decoded[i]")


def main():
    pack, cpu, *paths = sys.argv[1:]
    os.sched_setaffinity(0, {int(cpu)})
    hosts = dict(zip(("c", "base", "candidate"), map(Path, paths), strict=True))
    hosts["repeat"] = hosts["candidate"]
    scripts = {name + "." + variant: script
               for name, source in pipelines(Path(pack).resolve()).items()
               for variant, script in variants(source)}
    writer = csv.writer(sys.stdout, lineterminator="\n")
    writer.writerow("seed round case role result cpu_ms wall_ms".split())
    expected = {}
    for seed in (6201, 6202):
        rng = random.Random(seed)
        for i in range(12):
            cases = [*scripts, "gc_inc", "gc_gen", "coroutine"]
            rng.shuffle(cases)
            for case in cases:
                for role in rng.sample(list(hosts), len(hosts)):
                    result, cpu_ms, wall = run(hosts[role], case, scripts, None)
                    family = case.rsplit(".", 1)[0] if case in scripts else case
                    if expected.setdefault(family, result) != result or cpu_ms <= 0:
                        raise ValueError((case, role, result))
                    writer.writerow([seed, i, case, role, result, cpu_ms, wall])
            sys.stdout.flush()


if __name__ == "__main__":
    main()
