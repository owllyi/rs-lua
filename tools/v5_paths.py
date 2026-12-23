"""Reproduce the x86-64 d4bb601 path ledger using the base_ir Lackey wrapper."""
import argparse
from pathlib import Path
import subprocess
import tempfile

from base_ir import disassemble, trace_paths, trace_segments


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("luac", "depth8", "reference", "candidate", "lackey"):
        parser.add_argument(name, type=Path)
    parser.add_argument("--bias", type=lambda value: int(value, 0), default=0x4800000)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as tmp:
        empty = Path(tmp) / "loop.lc"
        subprocess.run([args.luac, "-s", "-o", empty, "-"], check=True,
                       input=b"local n=tonumber(arg[1]);for i=1,n do end;print(n)\n")
        for label, host in (("C", args.reference), ("V5", args.candidate)):
            ins = disassemble(host)
            paths = trace_paths(args.lackey, host, args.depth8, ins, args.bias)
            counts = trace_segments(args.lackey, host, empty, ins, args.bias, 24)
            # 24 iterations, 23 taken backedges and one exit.
            (loop,) = [path for path, n in counts.items() if n == 23]
            paths["FORLOOP"] = loop
            call, ret = paths["CALL"], paths["RETURN1"]
            shared = 0
            for left, right in zip(reversed(call), reversed(ret)):
                if left != right:
                    break
                shared += 1
            print(label, "shared suffix", shared)
            for name in ("FORLOOP", "CALL", "RETURN1", "MOVE", "GETUPVAL"):
                path = paths[name]
                print(label, name, len(path))
                for index, pc in enumerate(path, 1):
                    _, op, operands = ins[pc]
                    print(index, hex(pc), op, operands)


if __name__ == "__main__":
    main()
