"""Measure VM events, never elapsed time. Run trusted binaries only."""
import argparse
import csv
import subprocess
import sys
from pathlib import Path

from run import GROUPS, SOURCE, invoke


def sample(binary, case, expected):
    setup, marker, _ = SOURCE.partition("local start=os.clock()")
    assert marker
    chunk = f"local case='{case}'\n" + setup + """
return function()
  local checksum=0
  for i=1,7 do checksum=checksum+fn(17+i%7) end
  return checksum
end
"""
    p = subprocess.run([binary], input=chunk, capture_output=True, text=True,
                       timeout=30, check=True)
    assert p.stdout.strip() == expected, (case, p.stdout, expected)
    counts = {}
    for line in p.stderr.splitlines():
        prefix, kind, name, value = line.split(",")
        assert prefix == "vm" and kind in ("dispatch", "event")
        assert name not in counts and name != "UNKNOWN"
        counts[name] = int(value)
    def total(names):
        return sum(counts.get(k, 0) for k in names.split())
    assert total("GetHit GetMiss") == total("GETTABUP GETTABLE GETI GETFIELD SELF")
    assert total("SetHit SetMiss") == total("SETTABUP SETTABLE SETI SETFIELD")
    assert counts["LuaFrame"] and counts["ReturnCommit"]
    if case in ("pool", "churn", "motion"):
        assert total("TableCreate") == {"pool": 455, "churn": 28679, "motion": 0}[case]
    return counts


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("reference", type=Path)
    parser.add_argument("binary", type=Path)
    args = parser.parse_args()
    rows = []
    for case in (" ".join(GROUPS.values()) + " small hot wide skew").split():
        (_, checksum), _, _ = invoke(args.reference.resolve(), case, 7)
        for trial in range(3):
            counts = sample(args.binary.resolve(), case, checksum)
            rows.append(dict(case=case, trial=trial, checksum=checksum, **counts))
    keys = ["case", "trial", "checksum"]
    keys += sorted(set().union(*rows).difference(keys))
    writer = csv.DictWriter(sys.stdout, keys, restval=0)
    writer.writeheader()
    writer.writerows(rows)


if __name__ == "__main__":
    main()
