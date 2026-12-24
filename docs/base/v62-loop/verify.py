"""Cross-check recorded trace segments and the unchanged dispatch tail."""
import csv
from pathlib import Path

root = Path(__file__).parent
lines = (root / "paths.txt").read_text().splitlines()
paths = {}
for r in csv.DictReader((root / "trace.csv").read_text().splitlines()):
    label = " ".join([r["host"], r["case"], r["path"]])
    assert label == lines.pop(0)
    segment = [lines.pop(0) for _ in range(int(r["ir"]))]
    for ins in segment:
        int(ins.split()[0], 16)
    paths[label] = segment
assert not lines
a, b = (paths[h + " array FORLOOP"] for h in ("base", "lazy"))
assert len(a) == 56 and len(b) == 46
for x, y in zip(a[-17:], b[-17:]):
    assert x == y or x.split()[:2] == y.split()[:2] == ["b8af2", "ja"]
for name, path in (("base", a), ("lazy", b)):
    print(name, "body", len(path)-17, "tail", len(path[-17:]))
