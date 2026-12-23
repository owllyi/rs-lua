"""Check C22 provenance and evidence from the repository root (Linux, full release)."""

import argparse
import csv
import hashlib
from pathlib import Path
import re
import subprocess
import sys

DOC = Path("docs/base")
REMOVED = re.compile(
    r"run_prefix|registers_checked|starts_in|inline\s*\(always\)|cached_loop"
    r"|execute_prefix|profile-(?:generate|use)|target-cpu=native|BODIES"
    r"|leaf_cache|call_certified|interned_literal"
)


def require(ok, label):
    if not ok:
        raise ValueError(label)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("lua_src", type=Path)
    args = parser.parse_args()
    sources = (DOC / "lua551-source.sha256").read_text().splitlines()
    for line in sources:
        digest, name = line.split()
        require(hashlib.sha256((args.lua_src / name).read_bytes()).hexdigest() == digest, name)
    index = subprocess.check_output(
        [sys.executable, "-B", "tools/base_opcodes.py", args.lua_src]
    )
    require(index == (DOC / "opcodes.md").read_bytes(), "stale opcode locations")
    names = re.findall(r"^\|\d+\|`(OP_\w+)`", index.decode(), re.M)
    with Path("target/stack-probe/opcodes.csv").open() as stream:
        rows = list(csv.DictReader(stream))
    require(len(rows) == len(names) == 85, "incomplete coverage")
    for op, row in enumerate(rows):
        require((op, names[op]) == (int(row["id"]), row["opcode"]), row)
        counts = [int(row[k]) for k in ("control", "activation", "mixed", "large")]
        require(min(counts) >= 0, row)
        if op < 83:
            require(sum(counts) > 0 and row["evidence"] == "count hook", row)
        elif op == 83:
            require(not any(counts) and "entry" in row["evidence"], row)
        else:
            require(not any(counts[:-1]) and counts[-1] > 0, row)
            require(row["large"] == rows[4]["large"] and "PC + 2" in row["evidence"], row)
    # Check exact historical scope, even if the local git abbreviation length varies.
    roots = ["src", "build.rs", "Cargo.toml", "rust-macros"]
    history = subprocess.check_output(
        ["git", "log", "--format=%H", "9460818", "--", *roots], text=True
    ).splitlines()
    ledger = (DOC / "cleanup.md").read_text()
    require(len(history) == 39, "incomplete baseline history")
    for commit in history:
        require(commit[:7] in ledger, commit)
    files = subprocess.check_output(
        ["git", "ls-files", "--", *roots, "Makefile"], text=True
    ).splitlines()
    for name in files:
        match = REMOVED.search(Path(name).read_text())
        require(not match, (name, match))
    symbols = subprocess.check_output(["nm", "-C", "target/release/lua"], text=True)
    runs = re.findall(r" [tT] rs_lua::core::lvm::runtime::execute::run$", symbols, re.M)
    require(len(runs) == 1, "unexpected interpreter symbol count")
    print(f"{len(sources)} reference digests, 85 mappings, 83 count hooks + 2 indirect")
    print(f"{len(history)} historical commits, {len(files)} source/build files, one run symbol")


if __name__ == "__main__":
    main()
