"""Optional paired diagnostic. Changes one call in a private math.lua copy.

Does not count as an original-script run. Batch validation still checks every
printed variable field and the two engines must agree on those fields too.
"""
import csv
import itertools
import os
from pathlib import Path
import statistics
import sys
import tempfile

import measure_official as measure
import official


def replay(src, tests, seed_file, result):
    name = "math.lua"
    raw = official.reviewed(tests, name)
    needle = b"local x, y = math.randomseed()"
    if raw.count(needle) != 1:
        raise ValueError("unexpected seed call")
    with seed_file.open(newline="") as f:
        rows = [(int(r["seed1"]), int(r["seed2"])) for r in csv.DictReader(f)]
    if len(rows) != 60 or not all(-(1 << 63) < x < (1 << 63) for pair in rows for x in pair):
        raise ValueError("expected 60 signed integer pairs")
    root = official.ROOT
    os.sched_setaffinity(0, {measure.CPU})
    with tempfile.TemporaryDirectory(dir=root / "target") as tmp:
        c = measure.build(Path(tmp), "c", src, src / "liblua.a")
        rs = measure.build(Path(tmp), "rust", root / "src/c_api/include", root / "target/release/librs_lua.a")
        ratios = []
        with result.open("w", newline="") as stream:
            out = csv.writer(stream, lineterminator="\n")
            out.writerow(["seed1", "seed2", "first", "c_ns", "rust_ns"])
            for (x, y), order in zip(rows, itertools.cycle([(c, rs), (rs, c)])):
                source = raw.replace(needle, f"local x, y = math.randomseed({x}, {y})".encode())
                results = {host: measure.batch(host, name, source, 1) for host in order}
                if results[c][1:] != results[rs][1:]:
                    raise ValueError(f"math output differs at seed {x}, {y}")
                ct, rt = results[c][0], results[rs][0]
                ratios.append(rt / ct)
                out.writerow([x, y, order[0].name, ct, rt])
    print(f"60 seed pairs, math replay Rust/C median {statistics.median(ratios):.4f}")


if __name__ == "__main__":
    if len(sys.argv) != 4:
        raise SystemExit("usage: math_replay.py LUA_SRC LUA_TESTS OUTPUT")
    source, suite, dest = map(Path, sys.argv[1:])
    replay(source, suite, official.ROOT / "docs/diagnostics/math-seeds.csv", dest)
