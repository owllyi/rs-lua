"""Check one continuous Linux native soak, including shutdown and build identity."""
import argparse
import csv
import hashlib
import math
from pathlib import Path


HEADER = (
    "segment,wall_s,segment_cpu_s,mode,cycles,oom_recoveries,"
    "vm_before_gc,vm_after_gc,rss_kib,items_created,items_dropped,"
    "callbacks_created,callbacks_dropped,steps_created,steps_dropped"
).split(",")


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def verify(directory, seconds, interval, candidate=None):
    if not isinstance(seconds, int) or not isinstance(interval, int) or min(seconds, interval) <= 0:
        raise ValueError("positive duration and interval required")
    if (directory / "exit").read_text().strip() != "0":
        raise ValueError("host did not complete VM shutdown successfully")
    if (directory / "stderr.log").stat().st_size:
        raise ValueError("host wrote diagnostics to stderr.log")
    logs = list(directory.glob("*.csv"))
    if len(logs) != 1:
        raise ValueError("expected one continuous CSV log")
    hashes = {}
    for line in (directory / "digests").read_text().splitlines():
        checksum, name = line.split(maxsplit=1)
        key = Path(name).name
        if key in hashes:
            raise ValueError(f"duplicate digest for {key}")
        hashes[key] = checksum
    for name in ("librs_lua.rlib", "native_soak.rs", "native_soak.sh"):
        frozen = directory / name
        if name != "librs_lua.rlib" and not frozen.exists():
            frozen = directory / ("tests" if name.endswith(".sh") else "tools") / name
        if hashes.get(name) != digest(frozen):
            raise ValueError(f"checksum mismatch for {name}")
    if hashes.get(logs[0].name) != digest(logs[0]):
        raise ValueError("changed CSV log")
    if candidate is not None and digest(candidate) != hashes["librs_lua.rlib"]:
        raise ValueError("candidate differs from the tested library")
    wall = total_cpu = cycles = segments = 0
    vm, rss = [], []
    with logs[0].open(newline="") as stream:
        rows = csv.reader(stream, strict=True)
        if next(rows, None) != HEADER:
            raise ValueError("unexpected native soak header")
        for segments, row in enumerate(rows, 1):
            if len(row) != len(HEADER) or int(row[0]) != segments:
                raise ValueError(f"missing or malformed segment {segments}")
            stop, cpu = map(float, row[1:3])
            if not math.isfinite(stop) or not math.isfinite(cpu) or cpu <= 0:
                raise ValueError(f"invalid time in segment {segments}")
            # Wall time is rounded to milliseconds. A delayed segment may
            # legitimately be longer than requested, the last one shorter.
            if (wall > seconds or stop <= wall or stop + 0.0011 < min(wall + interval, seconds)
                    or total_cpu + cpu > stop + 0.01):
                raise ValueError(f"inconsistent timing at segment {segments}")
            if row[3] != ("incremental" if segments % 2 else "generational"):
                raise ValueError(f"incorrect GC mode at segment {segments}")
            n, recoveries, before, after, resident, *counts = map(int, row[4:])
            if n <= cycles or n % 16 or recoveries != (n + 63) // 64:
                raise ValueError(f"incorrect cycle or recovery count at segment {segments}")
            # One userdata per job, per recovery and per extra state shutdown.
            # Every even job also creates a Rust continuation.
            items = n + recoveries + segments
            if counts != [items, items, n, n, n // 2, n // 2]:
                raise ValueError(f"ownership mismatch at segment {segments}")
            if min(before, after, resident) <= 0:
                raise ValueError(f"missing memory samples at segment {segments}")
            vm.append(after)
            rss.append(resident)
            wall, cycles = stop, n
            total_cpu += cpu
    if wall < seconds or segments > (seconds + interval - 1) // interval:
        raise ValueError(f"wrong duration or interval, got {segments} segments and {wall}s")
    return {
        "sha256": hashes["librs_lua.rlib"], "segments": segments,
        "wall_s": wall, "cpu_s": round(total_cpu, 6),
        "cycles": cycles, "oom_recoveries": recoveries,
        "userdata_released": items, "callbacks_released": cycles,
        "continuations_released": cycles // 2,
        "vm_after_gc_bytes": [min(vm), max(vm)], "rss_kib": [min(rss), max(rss)],
    }


if __name__ == "__main__":
    import json

    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    parser.add_argument("seconds", type=int)
    parser.add_argument("interval", type=int)
    parser.add_argument("--candidate", type=Path)
    args = parser.parse_args()
    try:
        result = verify(args.directory, args.seconds, args.interval, args.candidate)
    except (OSError, ValueError, csv.Error) as error:
        parser.error(str(error))
    print(json.dumps(result, sort_keys=True))
