"""Compare recurring p05 dispatch paths on x86-64 with the base_ir wrapper."""
import argparse
from pathlib import Path
import re
import subprocess
import tempfile

from base_ir import disassemble, trace_segments


def trace(args, host, chunk):
    instructions = disassemble(host)
    segments = trace_segments(args.lackey, host, chunk, instructions, args.bias, 300)
    # Counter preserves the first observation. The first CALL grows the
    # frame chain, so its recurring path starts on iteration two.
    paths = [(path, n) for path, n in segments.items() if n >= 23]
    if [n for _, n in paths] != [97, 24, 24, 23, 23]:
        raise ValueError("Unexpected dispatch shape, inspect the bytecode and trace")
    result = {}
    for name, (path, _) in zip(("MOVE", "ADD", "RETURN1", "FORLOOP", "CALL"), paths):
        ops = []
        for pc in path:
            _, op, operands = instructions[pc]
            if op.startswith("j"):
                operands = re.sub(r"^\s*[0-9a-f]+ <.*>$", "", operands)
            ops.append(op + re.sub(r"rip[+-]0x[0-9a-f]+", "rip", operands))
        result[name] = path, ops
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("luac", "reference", "baseline", "candidate", "lackey"):
        parser.add_argument(name, type=Path)
    parser.add_argument("--bias", type=lambda s: int(s, 0), default=0x4800000)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as directory:
        chunk = Path(directory) / "call.lc"
        source = (Path(__file__).resolve().parents[1] / "tests/lua/p05.lua").read_text()
        source = source.replace("2000000", "24").replace("return x\n", "print(x)\n")
        subprocess.run([args.luac, "-o", chunk, "-"], input=source, text=True, check=True)
        results = [trace(args, h, chunk) for h in (args.reference, args.baseline, args.candidate)]
    # Exact PC identity only. Replicated dispatches (notably C Lua's
    # computed gotos) need not have a common suffix at the same addresses.
    for label, paths in zip(("C", "baseline", "candidate"), results):
        suffix = 0
        for pcs in zip(*(reversed(path) for path, _ in paths.values())):
            if len(set(pcs)) != 1:
                break
            suffix += 1
        print(label, "shared tail per dispatch", suffix, "per iteration", suffix * 8)
        call, ret = paths["CALL"][0], paths["RETURN1"][0]
        frame_tail = 0
        for left, right in zip(reversed(call), reversed(ret)):
            if left != right:
                break
            frame_tail += 1
        print(label, "call only", len(call) - frame_tail,
              "return only", len(ret) - frame_tail,
              "shared before common dispatch", frame_tail - suffix)
    print("op C baseline candidate moved changed")
    for name in results[0]:
        (ref, _), (before, old), (after, new) = [r[name] for r in results]
        moved = sum(a != b for a, b in zip(before, after)) if len(old) == len(new) else "-"
        print(name, len(ref), len(old), len(new), moved, old != new)
    print("total", *(sum(len(p) * (4 if k == "MOVE" else 1)
                         for k, (p, _) in r.items()) for r in results))


if __name__ == "__main__":
    main()
