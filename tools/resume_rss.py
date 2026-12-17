"""Linux RSS samples during the nested coroutine soak, one process per host."""
import argparse
import csv
from pathlib import Path
import subprocess
import tempfile
import time

ROOT = Path(__file__).resolve().parents[1]


def observe(host, binary, rounds, writer):
    with tempfile.TemporaryFile(mode="w+t") as log:
        start = time.monotonic()
        with subprocess.Popen([binary, "-E", "tests/resume_stress.lua", str(rounds)],
                              cwd=ROOT, stdout=log, stdin=subprocess.DEVNULL) as child:
            status = Path(f"/proc/{child.pid}/status")
            count = 0
            try:
                while child.poll() is None:
                    elapsed = time.monotonic() - start
                    if elapsed > 300:
                        raise TimeoutError(host)
                    try:
                        lines = status.read_text().splitlines()
                    except (FileNotFoundError, ProcessLookupError):
                        break
                    memory = {line.split(":")[0]: int(line.split()[1]) for line in lines
                              if line.startswith(("VmRSS:", "VmHWM:"))}
                    if len(memory) == 2:
                        count += 1
                        writer.writerow([host, round(elapsed, 3), memory["VmRSS"], memory["VmHWM"]])
                    time.sleep(0.1)
                child.wait(timeout=5)
            finally:
                if child.poll() is None:
                    child.kill()
            if child.returncode or not count:
                raise RuntimeError((host, child.returncode, count))
        log.seek(0)
        lines = [line.split() for line in log]
        for mode in ("incremental", "generational"):
            rows = [r for r in lines if r and r[0] == mode]
            if rows[-1] != [mode, str(rounds), "resume", "chains", "OK"]:
                raise RuntimeError((mode, rows[-1:]))
            print(host, *rows[-2], flush=True)


if __name__ == "__main__":
    args = argparse.ArgumentParser(description=__doc__)
    args.add_argument("reference", type=Path)
    args.add_argument("output", type=Path)
    args.add_argument("--rounds", type=int, default=100000)
    opt = args.parse_args()
    with opt.output.open("x", newline="") as out:
        table = csv.writer(out, lineterminator="\n")
        table.writerow(["host", "seconds", "rss_kib", "hwm_kib"])
        observe("c", opt.reference.resolve(strict=True), opt.rounds, table)
        observe("rust", ROOT / "target/release/lua", opt.rounds, table)
