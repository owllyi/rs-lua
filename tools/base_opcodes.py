"""Index the Lua 5.5.1 dispatch cases. This checks structure, not behavior."""
import argparse
from collections import defaultdict
from pathlib import Path
import re

ROOT = Path(__file__).resolve().parents[1]
EXECUTE = ROOT / "src/core/lvm/runtime/execute.rs"
OP = r"OP_[A-Z0-9_]+"


def handlers(names):
    cases = defaultdict(list)
    lines = EXECUTE.read_text().splitlines()
    dispatch = next(s for s in lines if s.strip() == "match op {")
    indent = len(dispatch) - len(dispatch.lstrip()) + 4
    parents = []
    current = None
    for line, source in enumerate(lines, 1):
        if "code.extra()" in source:
            parents.append(current)
            cases["OP_EXTRAARG"].append(line)
        # Only top-level opcode arms in luaV_execute. Fail if a new format hides an arm.
        if not source.startswith(" " * indent + "OP_"):
            continue
        pattern = source.split("=>")[0].split(" if ")[0]
        ops = re.findall(OP, pattern)
        if "..=" in pattern:
            first, last = ops
            ops = names[names.index(first):names.index(last) + 1]
        current = ops[0]
        for name in ops:
            cases[name].append(line)
    if parents != ["OP_LOADKX", "OP_NEWTABLE", "OP_SETLIST"]:
        raise ValueError(f"Unexpected EXTRAARG consumers: {parents}")
    return cases


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("lua_src", type=Path)
    args = parser.parse_args()
    names = re.findall(r"^(" + OP + r")\b", (args.lua_src / "lopcodes.h").read_text(), re.M)
    rust = (ROOT / "src/defs/lopcodes.rs").read_text()
    numbers = re.findall(r"^pub\(crate\) const (" + OP + r"): u8 = (\d+);", rust, re.M)
    if len(names) != 85 or numbers != [(name, str(i)) for i, name in enumerate(names)]:
        raise ValueError("C and Rust opcode numbers differ or the input format changed")
    c = {}
    for line, source in enumerate((args.lua_src / "lvm.c").read_text().splitlines(), 1):
        match = re.search(r"vmcase\((" + OP + r")\)", source)
        if match:
            c[match[1]] = line
    rs = handlers(names)
    if set(names) != set(c) or set(names) != set(rs):
        raise ValueError(f"Missing or extra arms: {set(names) ^ set(c)}, {set(names) ^ set(rs)}")
    if len(rs["OP_EXTRAARG"]) != 3:
        raise ValueError("Expected LOADKX, NEWTABLE and SETLIST paired EXTRAARG reads")
    print("# Lua 5.5.1 opcode index\n")
    print("Regenerate with `python3 tools/base_opcodes.py /path/to/lua/src`.")
    print("Numbers and source locations only. EXTRAARG is consumed by its parent.")
    print("Grouped cases and guarded returns still require behavioral verification.\n")
    print("|ID|Opcode|lvm.c|execute.rs|")
    print("|---:|---|---:|---|")
    for i, name in enumerate(names):
        links = ", ".join(f"[{n}](../../src/core/lvm/runtime/execute.rs#L{n})" for n in rs[name])
        print(f"|{i}|`{name}`|{c[name]}|{links}|")


if __name__ == "__main__":
    main()
