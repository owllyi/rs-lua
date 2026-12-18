"""Verify one continuous soak log against the exact candidate interpreter."""
import argparse
import hashlib
import math
from pathlib import Path


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def verify(folder, candidate, seconds=86400):
    sha = digest(folder / "lua")
    if sha != digest(candidate) or sha != (folder / "sha256").read_text().split()[0]:
        raise ValueError("candidate, snapshot and recorded digest must match")
    rounds = beats = last = peak = 0
    elapsed = 0.0
    pending = complete = False
    with (folder / "day.log").open() as log:
        for i, line in enumerate(log, 1):
            row = line.split()
            if complete or not row:
                raise ValueError(f"unexpected record at line {i}")
            if row[0] in ("incremental", "generational"):
                mode, count, base, end = row
                baseline = float(base)
                if ((mode == "incremental") == pending or count != "100000"
                        or not math.isfinite(baseline) or baseline <= 0
                        or not 0 < float(end) < baseline + 256):
                    raise ValueError(f"invalid GC record at line {i}")
                pending = not pending
                rounds += int(not pending)
            elif row[0] == "heartbeat":
                _, n, stamp, rss = row
                if (pending or int(n) != rounds or rounds <= last
                        or not math.isfinite(float(stamp)) or float(stamp) <= elapsed
                        or int(rss) <= 0 or (not beats and rounds != 1)):
                    raise ValueError(f"invalid heartbeat at line {i}")
                beats += 1
                last, elapsed = rounds, float(stamp)
                peak = max(peak, int(rss))
            elif row[0] == "PASS":
                _, n, stamp = row
                if (pending or not beats or int(n) != rounds or rounds != last
                        or not math.isfinite(float(stamp)) or float(stamp) < elapsed):
                    raise ValueError("inconsistent final record")
                complete = True
            else:
                raise ValueError(f"unexpected record at line {i}: {line[:120]}")
    print(f"{sha} rounds={rounds} cpu={elapsed:.2f}s sampled_peak={peak}KiB")
    if not complete or elapsed < seconds:
        raise ValueError(f"requires final PASS and at least {seconds} CPU seconds")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path)
    parser.add_argument("candidate", type=Path)
    try:
        verify(**vars(parser.parse_args()))
    except (OSError, ValueError, IndexError) as error:
        parser.exit(1, f"Not accepted: {error}\n")
