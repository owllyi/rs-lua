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
    args = parser.parse_args()
    classes = ("compare", "conditional", "transfer", "stack", "move_address", "other")
    writer = csv.writer(sys.stdout, lineterminator="\n")
    writer.writerow(["host", "opcode", *classes, "total"])
    for host in ("jump", "switch", "v5"):
        exe = getattr(args, host)
        ins = disassemble(exe)
        paths = trace_paths(args.lackey, exe, args.depth8, ins, args.bias)
        total = Counter()
        for opcode, path in paths.items():
            counts = Counter(instruction_class(*ins[pc][1:]) for pc in path)
            total.update(counts)
            writer.writerow([host, opcode, *(counts[k] for k in classes), len(path)])
        writer.writerow([host, "ALL", *(total[k] for k in classes), sum(total.values())])


if __name__ == "__main__":
    main()
