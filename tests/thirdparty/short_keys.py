"""Extract full-process short-key counts from bench.py --profile --pipeline."""

import csv
from pathlib import Path
import sys

PACKAGES = ("dkjson", "json.lua", "lunajson", "lua-cjson")
EVENTS = ("ShortLookup", "ShortProbe", "ShortLink", "ShortHit", "ShortUpdate", "ShortInsert")


def read_run(path):
    counts = {p + "/pipeline": {} for p in PACKAGES}
    with path.open(newline="") as source:
        for row in csv.DictReader(source):
            if row["kind"] != "event" or row["name"] not in EVENTS:
                continue
            package, name = row["package"], row["name"]
            if package not in counts or name in counts[package]:
                raise ValueError(f"{path}: unexpected or duplicate {package} {name}")
            if row["reps"] != "25" or row["checksum"] != "277950":
                raise ValueError(f"{path}: unexpected workload")
            value = int(row["full"])
            if value < 0 or value - int(row["warm"]) != int(row["delta"]):
                raise ValueError(f"{path}: inconsistent {name}")
            counts[package][name] = value
    for package, events in counts.items():
        if set(events) != set(EVENTS):
            raise ValueError(f"{path}: incomplete profile for {package}")
        values = [events[name] for name in EVENTS]
        lookups, probes, links, hits, updates, _ = values
        if not (updates <= hits <= lookups and hits <= probes and links <= probes <= lookups + links):
            raise ValueError(f"{path}: inconsistent counts for {package}")
        yield package, values


if __name__ == "__main__":
    if len(sys.argv) < 2:
        raise SystemExit("usage: short_keys.py PROFILE.csv ...")
    writer = csv.writer(sys.stdout, lineterminator="\n")
    writer.writerow(["run", "package", *EVENTS])
    for run, filename in enumerate(sys.argv[1:], 1):
        for package, values in read_run(Path(filename)):
            writer.writerow([run, package, *values])
