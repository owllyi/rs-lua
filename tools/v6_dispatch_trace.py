"""Show the recurring dynamic instructions behind v6_dispatch_map, Linux x86-64."""
import argparse
from pathlib import Path

from base_ir import disassemble, trace_paths
from v6_dispatch_map import partition


def render(paths, instructions):
    for region, sequence in partition(paths).items():
        copies = {"frame_twice": 2, "dispatch_four": len(paths)}.get(region, 1)
        body = sequence[:len(sequence) // copies]
        if body * copies != sequence:
            raise ValueError(f"Nonidentical copies of {region}")
        yield f"{region} {copies}"
        for pc in body:
            _, op, args = instructions[pc]
            # objdump branch symbols vary across rebuilds. Preserve target addresses.
            yield f"{pc:x} {op:7} {args.split('<', 1)[0].strip()}".rstrip()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("depth8", "binary", "lackey"):
        parser.add_argument(name, type=Path)
    parser.add_argument("--bias", type=lambda s: int(s, 0), default=0x4800000)
    args = parser.parse_args()
    ins = disassemble(args.binary)
    paths = trace_paths(args.lackey, args.binary, args.depth8, ins, args.bias)
    print("\n".join(render(paths, ins)))


if __name__ == "__main__":
    main()
