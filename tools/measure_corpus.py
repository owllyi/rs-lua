"""Measure independent whole-corpus passes, including allocation and collection."""
import csv
from pathlib import Path
from paired import measure

base = Path("target/corpus")
with (base / "sources.csv").open() as stream:
    src = [base / row["file"] for row in csv.DictReader(stream)]
assert len(src) == 34
cases = {"all-text": [0, 3, *src], "all-binary": [1, 8, *(f.with_suffix(".ref") for f in src)]}
measure({"c": base / "compile-c", "rs": base / "compile-rs"}, cases, base / "timings.csv")
