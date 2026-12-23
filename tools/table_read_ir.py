"""Estimate marginal Ir per table hit using a common Lua 5.5.1 bytecode pair."""
import argparse
import re
import subprocess
import tempfile
from pathlib import Path

from base_ir import digest


def measure(wrapper, output, host, chunk, iterations):
    runner = (["bash", wrapper, output] if wrapper else
              ["valgrind", "--tool=callgrind", f"--callgrind-out-file={output}"])
    output.unlink(missing_ok=True)
    proc = subprocess.run([*runner, host, "-E", chunk, str(iterations)],
                          check=True, capture_output=True, timeout=120)
    if proc.stdout.strip() != b"77":
        raise ValueError(f"wrong result from {host}: {proc.stdout!r}")
    lines = output.read_text().splitlines()
    if "events: Ir" not in lines:
        raise ValueError("expected only Callgrind Ir events")
    total, = (int(line.split()[1]) for line in lines if line.startswith("totals:"))
    return total


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("luac", type=Path)
    parser.add_argument("hosts", type=Path, nargs="+")
    parser.add_argument("--wrapper", type=Path)
    args = parser.parse_args()
    print("luac", digest(args.luac))
    for host in args.hosts:
        print("host", host.name, digest(host))
    with tempfile.TemporaryDirectory() as directory:
        root = Path(directory)
        for key, opcode in [('k', 'GETTABLE'), ('1', 'GETI'), ('"a"', 'GETFIELD')]:
            chunks = []
            for reps in (1, 5):
                src = root / "read.lua"
                body = f"x=t[{key}];" * reps
                src.write_text("local t,k,x={77,a=77},1,0; for i=1,tonumber(arg[1]) do "
                               + body + " end; print(x)")
                chunk = root / f"read{reps}.lc"
                listing = subprocess.check_output(
                    [args.luac.resolve(), "-l", "-o", chunk.name, src.name],
                    cwd=root, text=True, timeout=10)
                # arg[1] also emits GETI before the loop. Only count its body.
                _, body_listing, _ = re.split(r"\b(?:FORPREP|FORLOOP)\b", listing)
                if len(re.findall(rf"\b{opcode}\b", body_listing)) != reps:
                    raise ValueError(f"unexpected {opcode} count in bytecode")
                chunks.append(chunk)
            for host in args.hosts:
                counts = [measure(args.wrapper, root / "out", host.resolve(), chunk, n)
                          for chunk in chunks for n in (1000, 11000)]
                marginal = (counts[3] - counts[2] - counts[1] + counts[0]) / 40000
                print(opcode, host.name, counts, "Ir/hit", marginal, flush=True)


if __name__ == "__main__":
    main()
