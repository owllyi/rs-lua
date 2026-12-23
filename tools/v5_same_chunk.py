"""Compare native CPU time and simulated instruction/branch counts on identical chunks.

Run from repository root under taskset. Pass Lua source dir, two V5 executables
and the loader used with VG_ROOT. CSV goes to stdout.
"""
import csv
import hashlib
import os
from pathlib import Path
import random
import subprocess
import sys
import tempfile


def run(root, before, after, loader, work):
    vg = Path(os.environ["VG_ROOT"])
    hosts = {"c": root / "lua", "before": before, "after": after}
    out = csv.writer(sys.stdout, lineterminator="\n")
    out.writerow(["case", "sha256", "host", "iterations", "round", "cpu_s",
                  "Ir", "Bc", "Bcm", "Bi", "Bim"])
    chunks = {}
    for case in ("p05", "p06", "p07"):
        src = Path(f"tests/lua/{case}.lua").read_text()
        array = case == "p06"
        literal = "1,60" if array else "2000000"
        if src.count(literal) != 1:
            raise ValueError(case)
        for scale in (1, 2):
            n = 32768 * scale
            code = src.replace(literal, f"1,{scale}" if array else str(n))
            expected = n * (32769 if array else n + 1) // 2
            chunk = work / f"{case}-{scale}.lc"
            subprocess.run([root / "luac", "-s", "-o", chunk, "-"],
                           input=code, text=True, check=True)
            digest = hashlib.sha256(chunk.read_bytes()).hexdigest()
            chunks[case, n] = (chunk, expected, digest)
    runner = work / "run.lua"
    runner.write_text("""local f = assert(loadfile(arg[1], "b"))
local expected, count = tonumber(arg[2]), tonumber(arg[3])
local t = os.clock()
for j = 1,count do assert(f() == expected) end
print(os.clock()-t)
""")
    for (case, n), (chunk, expected, digest) in chunks.items():
        for label, exe in hosts.items():
            profile = work / "profile"
            subprocess.run([vg / "bin/valgrind.bin", "--quiet",
                            f"--extra-debuginfo-path={vg}", "--tool=callgrind",
                            "--branch-sim=yes", f"--callgrind-out-file={profile}",
                            loader, "--library-path", vg / "lib/x86_64-linux-gnu",
                            exe, "-E", runner, chunk, str(expected), "1"],
                           env=dict(os.environ, VALGRIND_LIB=str(vg / "libexec/valgrind")),
                           check=True, stdout=subprocess.DEVNULL)
            lines = profile.read_text().splitlines()
            events = next(x.split()[1:] for x in lines if x.startswith("events:"))
            values = next(x.split()[1:] for x in lines if x.startswith("summary:"))
            if events != "Ir Bc Bcm Bi Bim".split() or len(values) != len(events):
                raise ValueError((events, values))
            out.writerow([case, digest, label, n, 0, "", *values])
            sys.stdout.flush()
    rng = random.Random(4901)
    for trial in range(1, 13):
        for case, n in rng.sample(list(chunks), len(chunks)):
            chunk, expected, digest = chunks[case, n]
            for label in rng.sample(list(hosts), len(hosts)):
                seconds = float(subprocess.check_output(
                    [hosts[label], "-E", runner, chunk, str(expected), "32"]))
                out.writerow([case, digest, label, n, trial, seconds, *[""] * 5])
        sys.stdout.flush()


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as directory:
        run(*map(Path, sys.argv[1:]), Path(directory))
