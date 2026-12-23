"""Partition depth8 by exact dynamic instruction address suffix, Linux x86-64."""
import argparse
from collections import Counter
import csv
from pathlib import Path
import sys

from base_ir import disassemble, trace_paths, instruction_class


def common(paths):
    count = 0
    for row in zip(*(reversed(path) for path in paths)):
        if len(set(row)) != 1:
            break
        count += 1
    return count


def partition(paths):
    call, ret = paths["CALL"], paths["RETURN1"]
    tail = common(paths.values())
    frame = common([call, ret])
    rows = {}
    for name, path in paths.items():
        end = len(path) - (frame if name in ("CALL", "RETURN1") else tail)
        rows[name] = path[:end]
    rows["frame_twice"] = call[len(call)-frame:len(call)-tail] * 2
    rows["dispatch_four"] = call[len(call)-tail:] * len(paths)
    if Counter(pc for path in rows.values() for pc in path) != Counter(
            pc for path in paths.values() for pc in path):
        raise ValueError("Instruction addresses do not balance")
    return rows


def rsp_counts(ins, path):
    """Explicit RSP-relative accesses only, overlapping instruction classes."""
    reads = writes = 0
    for pc in path:
        _, op, args = ins[pc]
        if "[rsp" not in args or op in ("lea", "nop"):
            continue
        if op in ("cmp", "test") or "[rsp" not in args.split(",")[0]:
            reads += 1
        elif op in ("add", "sub", "and", "or", "xor", "inc", "dec"):
            # The destination is RSP-relative and read before modification.
            reads += 1
            writes += 1
        elif op.startswith("mov"):
            writes += 1
        else:
            raise ValueError(f"Inspect RSP access at {pc:#x}: {op} {args}")
    return reads, writes


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for key in ("depth8", "jump", "switch", "v5", "lackey"):
        parser.add_argument(key, type=Path)
    parser.add_argument("--bias", type=lambda s: int(s, 0), default=0x4800000)
    args = parser.parse_args()
    writer = csv.writer(sys.stdout, lineterminator="\n")
    classes = ("compare", "conditional", "transfer", "stack", "move_address", "other")
    writer.writerow(["host", "region", *classes, "total", "unique_pc", "pc_blocks64",
                     "rsp_reads", "rsp_writes"])
    for key in ("jump", "switch", "v5"):
        exe = getattr(args, key)
        ins = disassemble(exe)
        paths = trace_paths(args.lackey, exe, args.depth8, ins, args.bias)
        rows = partition(paths)
        rows["all"] = tuple(pc for path in paths.values() for pc in path)
        for name, path in rows.items():
            counts = Counter(instruction_class(*ins[pc][1:]) for pc in path)
            writer.writerow([key, name, *(counts[c] for c in classes), len(path),
                             len(set(path)), len({pc // 64 for pc in path}), *rsp_counts(ins, path)])


if __name__ == "__main__":
    main()
