"""Audit direct C test imports without executing any test.

python3 tools/host_api.py docs/api-status.csv --csv target/host-imports.csv
Alternatively pass the current target/abi/symbols.csv from tools/abi.py.
The first group is Makefile HOSTS. The second includes additional C units
built explicitly with HOST_FLAGS in other targets, except benchmarks.
Use --also NAME to evaluate a proposed tests/c/NAME.c before registration.

Only undefined function names in the compiled C objects count. Macros
contribute the calls they expand into. Address references count, even if
a function is never called. Data exports, generated ABI/link probes and
indirect calls inside the library are excluded. This is not dynamic
coverage or evidence that the target was run.
"""
import argparse
import csv
import os
from pathlib import Path
import re
import shlex
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
TARGET = ROOT / "target"


def functions(path):
    with path.open(newline="") as f:
        names = [row["name"] for row in csv.DictReader(f) if row["kind"] == "function"]
    if len(names) != 156 or len(set(names)) != len(names):
        raise ValueError("expected 156 distinct Lua 5.5.1 public functions")
    return set(names)


def hosts(makefile):
    text = makefile.read_text().replace("\\\n", " ")
    group = re.search(r"^HOSTS\s*=\s*(.*)$", text, re.M)
    if not group:
        raise ValueError("Makefile HOSTS not found")
    main = set(group[1].split("#")[0].split())
    others = set(re.findall(r"\$\(HOST_FLAGS\)\s+tests/c/(\w+)\.c\b", text))
    return main, {h for h in others if not h.startswith("bench")} - main


def references(directory, host):
    if not re.fullmatch(r"[a-zA-Z0-9_]+", host):
        raise ValueError(f"invalid C test name {host!r}")
    obj = directory / (host + ".o")
    src = ROOT / "tests/c" / (host + ".c")
    subprocess.run([*shlex.split(os.getenv("CC", "cc")), "-std=c11", "-O2",
                    "-Wall", "-Wextra", "-Werror", "-I", ROOT / "src/c_api/include",
                    "-c", src, "-o", obj], check=True, timeout=60)
    text = subprocess.check_output([*shlex.split(os.getenv("NM", "nm")), "-P", "-u", obj],
                                   text=True, timeout=15)
    return {line.split()[0] for line in text.splitlines() if line.strip()}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("status", type=Path)
    parser.add_argument("--csv", type=Path)
    parser.add_argument("--also", action="append", default=[], metavar="NAME")
    args = parser.parse_args()
    names = functions(args.status)
    regular, other = hosts(ROOT / "Makefile")
    extra = set(args.also) - regular - other
    TARGET.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=TARGET) as tmp:
        units = {h: references(Path(tmp), h) & names for h in sorted(regular | other | extra)}
    selected = set()
    absent = names
    for group, members in (("HOSTS", regular), ("including other targets", other),
                           ("including proposed tests", extra)):
        if not members:
            continue
        selected.update(members)
        absent = names - set().union(*(units[h] for h in selected))
        print(f"{group} ({len(selected)} C units) import "
              f"{len(names) - len(absent)}/{len(names)} public functions")
        if absent:
            print("No direct reference to " + ", ".join(sorted(absent)))
    if args.csv:
        with args.csv.open("w", newline="") as f:
            writer = csv.writer(f, lineterminator="\n")
            writer.writerow(("function", "HOSTS", "other_targets", "proposed"))
            for name in sorted(names):
                writer.writerow([name, *(" ".join(h for h in sorted(group) if name in units[h])
                                         for group in (regular, other, extra))])
    return int(bool(absent))


if __name__ == "__main__":
    raise SystemExit(main())
