"""Check direct and indirect opcode evidence using Lua 5.5.1 count hooks."""
import argparse
from collections import Counter
from pathlib import Path
import re
import subprocess
import tempfile


ROOT = Path(__file__).resolve().parents[1]
HOST = ROOT / "target/stack-probe"


def run(*args):
    return subprocess.check_output(args, text=True, timeout=120)


def require(cond, label):
    if not cond:
        raise ValueError(label)


def trace_counts(name):
    rows = (HOST / f"{name}.c.out").read_bytes()
    require(rows == (HOST / f"{name}.rs.out").read_bytes(), name)
    lines = rows.decode().splitlines()
    return Counter(int(line.split()[5]) for line in lines if line.startswith("F "))


def count_chunk(luac, source, bytecode):
    subprocess.run([luac, "-o", bytecode, source], check=True)
    ref, rust = (run(HOST / f"control-{kind}", bytecode, "coverage") for kind in ("c", "rs"))
    require(ref == rust, f"counts differ for {source.name}")
    counts = dict(tuple(map(int, row.split())) for row in ref.splitlines())
    require(set(counts) == set(range(85)), "missing counts")
    return counts


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("lua_src", type=Path)
    args = parser.parse_args()
    luac = args.lua_src / "luac"
    names = re.findall(r"^(OP_\w+)\b", (args.lua_src / "lopcodes.h").read_text(), re.M)
    require(len(names) == 85, "expected Lua 5.5.1 opcode table")
    control = trace_counts("control")
    activation = trace_counts("activation")
    with tempfile.TemporaryDirectory(dir=HOST) as tmp:
        chunk = Path(tmp) / "input.luac"
        mixed = count_chunk(luac, ROOT / "tests/vm_opcode_paths.lua", chunk)
        listing = run(luac, "-l", "-p", chunk)
        require(re.search(r"^\s*1\s+\[\d+\]\s+VARARGPREP\b", listing, re.M),
                "main chunk must begin with VARARGPREP")
        # Exceed the 17-bit LOADK range without a handcrafted binary.
        large = Path(tmp) / "large.lua"
        n = (1 << 17) + 2
        with large.open("w") as f:
            f.write("local t={")
            for i in range(1, n + 1):
                f.write(f"{1000000 + i},")
            f.write(f"}} assert(#t=={n} and t[{n}]=={1000000 + n}) return 1\n")
        constants = count_chunk(luac, large, chunk)
    require(constants[4] > 0 and constants[4] == constants[84], "missing LOADKX pair")
    print("id,opcode,control,activation,mixed,large,evidence")
    for op, name in enumerate(names):
        counts = [control[op], activation[op], mixed[op], constants[op]]
        if op == 83:
            require(not any(counts), "unexpected VARARGPREP hook")
            method = "entry before first count at PC 1"
        elif op == 84:
            require(not any(counts[:3]), "unexpected standalone EXTRAARG")
            method = "LOADKX followed by PC + 2"
        else:
            require(sum(counts) > 0, f"no execution evidence for {name}")
            method = "count hook"
        print(op, name, *counts, method, sep=",")


if __name__ == "__main__":
    main()
