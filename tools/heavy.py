"""Execute reviewed heavy.lua with bounded lua_Alloc budgets on both engines."""
import csv
import hashlib
from pathlib import Path
import re
import resource
import subprocess
import sys
from tempfile import TemporaryDirectory

SHA = "fe806b885b962d67a1856d65c2d5cc0d0c2aa7c105b8321ced41498bdb1e2f8d"
REPORT = re.compile(
    rb"\nmemory: \t(\d+)\.0\nexpected error: \tnot enough memory\nsize:\t(\d+)\nOK\n"
    rb"limit=(\d+) peak=(\d+) refusals=(\d+) requested=(\d+) recovered=42 live=0 bytes=0\n"
)


def restrict():
    for kind, cap in ((resource.RLIMIT_CPU, 8), (resource.RLIMIT_AS, 128 << 20),
                      (resource.RLIMIT_CORE, 0), (resource.RLIMIT_FSIZE, 1 << 20)):
        soft, _ = resource.getrlimit(kind)
        if soft != resource.RLIM_INFINITY:
            cap = min(soft, cap)
        resource.setrlimit(kind, (cap, cap))


def run(exe, source, budget):
    with TemporaryDirectory(dir="target") as root:
        (Path(root) / "heavy.lua").write_bytes(source)
        result = subprocess.run([exe.resolve(), str(budget)], cwd=root, timeout=15,
                                capture_output=True, stdin=subprocess.DEVNULL,
                                preexec_fn=restrict, env={"LC_ALL": "C"})
    match = REPORT.fullmatch(result.stdout)
    if result.returncode or result.stderr or not match:
        raise SystemExit(f"{exe.name}, {budget} bytes: {result.returncode}, "
                         f"{result.stderr[:256]!r}, {result.stdout[:256]!r}")
    heap, length, limit, peak, denied, request = map(int, match.groups())
    if not (limit == budget and 0 < heap <= peak <= budget and length > 0
            and denied >= 1 and request > 0):
        raise SystemExit(f"impossible budget accounting: {match.groups()}")
    return (length, denied, heap, peak, request)


def main(tests, c, rust, output):
    source = (tests / "heavy.lua").read_bytes()
    if hashlib.sha256(source).hexdigest() != SHA:
        raise SystemExit("heavy.lua differs from the reviewed 5.5.1 input")
    rows = []
    for limit in (256 << 10, 1 << 20, 4 << 20):
        ref, other = [run(exe, source, limit) for exe in (c, rust)]
        # Exact heap sizes and the failed request depend on the table layout.
        if ref[:2] != other[:2]:
            raise SystemExit(f"length or refusal mismatch for {limit}: {ref} != {other}")
        print(f"heavy.lua: {limit} bytes, {ref[0]} keys, {ref[1]} refusals, "
              "memory error caught, reused state and closed cleanly")
        rows.extend([(limit, "C", *ref), (limit, "Rust", *other)])
    with output.open("w", newline="") as stream:
        writer = csv.writer(stream, lineterminator="\n")
        writer.writerow(["budget", "engine", "keys", "refusals", "reported", "peak", "request"])
        writer.writerows(rows)


if __name__ == "__main__":
    if len(sys.argv) != 5:
        raise SystemExit("usage: heavy.py TESTS HOST-C HOST-RUST RESULTS.csv")
    main(*map(Path, sys.argv[1:]))
