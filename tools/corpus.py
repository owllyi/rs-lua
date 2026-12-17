"""Measure actual text compilation. Never execute any program in this corpus."""
from pathlib import Path
import csv
import re
import subprocess
import sys

luac, tests = sys.argv[1:]
out = Path("target/corpus")
out.mkdir(exist_ok=True)
sources = sorted(Path(tests).glob("*.lua"))
if not sources:
    raise SystemExit("missing test corpus")
rowset = []
protos = []
for src in sources:
    local = out / src.name
    local.write_bytes(src.read_bytes())
    c1, c2, r1, r2 = (out / (src.stem+"."+name) for name in ("ref", "ref-s", "rs", "rs-s"))
    subprocess.run([luac, "-o", c1, local], check=True)
    subprocess.run([luac, "-s", "-o", c2, local], check=True)
    proc = subprocess.run(["target/debug/examples/compile", local, r1, r2],
                          capture_output=True, timeout=20)
    if proc.returncode == 1 and proc.stderr.startswith(b"Error: SyntaxError"):
        result = re.search(rb'line: (\d+), message: "(.*?)", near: \[(.*?)\]', proc.stderr)
        if not result:
            raise SystemExit(proc.stderr)
        line, error, token = result.groups()
        near = bytes(int(i) for i in token.split(b", ") if i).decode(errors="replace")
        rowset.append([src.name, 0, "", "", line.decode(), near[:30], error.decode()])
        continue
    if proc.returncode:
        raise SystemExit(f"{src.name} compiler failed: {proc.stderr!r}")
    for path in (r1, r2):
        subprocess.run([luac, "-p", path], check=True)
    result = subprocess.check_output(["target/debug/examples/compare", c1, r1], text=True)
    protos.extend([[src.name] + line.split("\t") for line in result.splitlines()])
    rowset.append([src.name, 1, int(c1.read_bytes() == r1.read_bytes()),
                   int(c2.read_bytes() == r2.read_bytes()), "", "", ""])

with (out / "sources.csv").open("w", newline="") as f:
    writer = csv.writer(f, lineterminator="\n")
    writer.writerow(["file", "compiled", "exact_debug", "exact_stripped", "line", "near", "reason"])
    writer.writerows(rowset)
counts = [sum(int(row[i] or 0) for row in rowset) for i in range(1, 4)]
print(f"Official source files {len(rowset)}, compiled {counts[0]}, exact full {counts[1]}, "
      f"exact stripped {counts[2]}. No scripts executed.")

mismatch = [row for row in protos if row[5]]
with (out / "different.csv").open("w", newline="") as f:
    writer = csv.writer(f, lineterminator="\n")
    writer.writerow(["file","proto","definition","c_count","rs_count","fields",
                     "pc","c_line","rs_line","c_op_a_b_c_k_hex","rs_op_a_b_c_k_hex"])
    writer.writerows(mismatch)
print(f"{len(protos)} paired prototypes, {len(mismatch)} with differences, "
      f"{sum('code' in r[5] for r in mismatch)} with differing instructions")

# This corpus is now a release gate. Keep both diagnostics above on failure.
if counts != [len(sources)] * 3 or mismatch:
    raise SystemExit("text compiler regression against luac")
