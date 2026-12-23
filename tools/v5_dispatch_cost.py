"""Compare shared depth8 bytecode on two Lua 5.5.1 dispatch builds and V5."""
import argparse
import csv
import sys
from collections import Counter
from pathlib import Path

from base_ir import disassemble, instruction_class, trace_paths


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for key in ("depth8", "jump", "switch", "v5", "lackey"):
        parser.add_argument(key, type=Path)
    parser.add_argument("--bias", type=lambda s: int(s, 0), default=0x4800000)
    parser.add_argument("--frames", action="store_true",
                        help="split CALL and RETURN1 at the shared frame entry")
    args = parser.parse_args()
    classes = ("compare", "conditional", "transfer", "stack", "move_address", "other")
    writer = csv.writer(sys.stdout, lineterminator="\n")
    writer.writerow(["host", "opcode", *classes, "total"])
    for host in ("jump", "switch", "v5"):
        exe = getattr(args, host)
        ins = disassemble(exe)
        paths = trace_paths(args.lackey, exe, args.depth8, ins, args.bias)
        if args.frames:
            call, ret = paths["CALL"], paths["RETURN1"]
            shared = 0
            for a, b in zip(reversed(call), reversed(ret)):
                if a != b:
                    break
                shared += 1
            if not shared:
                raise ValueError("No shared frame entry in this build")
            prefix = call[:-shared]
            vm = ins[call[0]][0]
            paths = {
                "CALL_VM": [pc for pc in prefix if ins[pc][0] == vm],
                "CALL_EXTERNAL": [pc for pc in prefix if ins[pc][0] != vm],
                "RETURN1_VM": ret[:-shared],
                "FRAME_TWICE": call[-shared:] + ret[-shared:],
            }
        total = Counter()
        for opcode, path in paths.items():
            counts = Counter(instruction_class(*ins[pc][1:]) for pc in path)
            total.update(counts)
            writer.writerow([host, opcode, *(counts[k] for k in classes), len(path)])
        writer.writerow([host, "ALL", *(total[k] for k in classes), sum(total.values())])


if __name__ == "__main__":
    main()
