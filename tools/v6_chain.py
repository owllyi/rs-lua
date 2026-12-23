"""Differential Ir for one unchanged caller across nine legal Lua behaviours."""
import argparse
import csv
from pathlib import Path
import subprocess
import sys
import tempfile

from base_ir import ROOT


def measure(wrapper, host, chunk, out, n, route, target):
    p = subprocess.run(["bash", wrapper, out, host, "-E", chunk, str(n), route, target],
                       capture_output=True, text=True, timeout=120, check=True)
    if list(map(int, p.stdout.split())) != [n*(n+1)//2, n if route == "method" else 0]:
        raise ValueError(p.stdout)
    lines = out.read_text().splitlines()
    if "events: Ir" not in lines:
        raise ValueError("Expected Ir only")
    total, = [int(line.split()[1]) for line in lines if line.startswith("totals:")]
    return total


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for key in ("luac", "wrapper", "c", "v5"):
        parser.add_argument(key, type=Path)
    args = parser.parse_args()
    writer = csv.writer(sys.stdout, lineterminator="\n")
    writer.writerow(["route", "target", "host", "n100", "n4100", "ir_per_iteration"])
    with tempfile.TemporaryDirectory() as tmp:
        chunk = Path(tmp) / "chain.lc"
        subprocess.run([args.luac, "-o", chunk, ROOT/"tests/v6_chain.lua"], check=True)
        for route in ("hit", "delegate", "method"):
            for target in ("lua", "host", "pause"):
                for host in ("c", "v5"):
                    lo, hi = [measure(args.wrapper, getattr(args, host), chunk,
                                      Path(tmp)/"out", n, route, target) for n in (100, 4100)]
                    writer.writerow([route, target, host, lo, hi, (hi-lo)/4000])
                    sys.stdout.flush()


if __name__ == "__main__":
    main()
