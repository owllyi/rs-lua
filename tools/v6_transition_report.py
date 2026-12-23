"""Check depth8 segment accounting and compare whole transitions, not just shared tails."""
import argparse
import csv
from pathlib import Path
import sys


GROUPS = {
    "call_return_frame": ("CALL", "RETURN1", "frame_twice"),
    "dispatch": ("dispatch_four",),
    "move_upvalue": ("MOVE", "GETUPVAL"),
}
KINDS = ("compare", "conditional", "transfer", "stack", "move_address", "other")
COUNTS = (*KINDS, "total", "rsp_reads", "rsp_writes")


def transitions(path):
    builds = {}
    with path.open(newline="") as file:
        for row in csv.DictReader(file):
            build, region = row["build"], row["region"]
            parts = builds.setdefault(build, {})
            counts = {key: int(row[key]) for key in COUNTS}
            if region in parts or min(counts.values()) < 0:
                raise ValueError(f"{build} {region}: duplicate or negative count")
            if sum(counts[k] for k in KINDS) != counts["total"]:
                raise ValueError(f"{build} {region}: instruction classes do not balance")
            parts[region] = counts
    if not builds:
        raise ValueError("No builds")
    expected = {name for group in GROUPS.values() for name in group}
    for build, parts in builds.items():
        if parts.keys() != expected | {"all"}:
            raise ValueError(f"{build}: missing or unknown region")
        for key in COUNTS:
            if sum(parts[r][key] for r in expected) != parts["all"][key]:
                raise ValueError(f"{build}: unbalanced {key}")
        # Both multiplicities were already applied by v6_dispatch_map.partition.
        sums = [sum(parts[r]["total"] for r in group) for group in GROUPS.values()]
        yield build, *sums, *(parts["all"][k] for k in ("total", "rsp_reads", "rsp_writes"))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("regions", type=Path)
    rows = list(transitions(parser.parse_args().regions))
    out = csv.writer(sys.stdout, lineterminator="\n")
    out.writerow(["build", *GROUPS, "total", "rsp_reads", "rsp_writes"])
    out.writerows(rows)
