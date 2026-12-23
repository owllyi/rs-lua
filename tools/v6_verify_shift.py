"""Compare recorded x86 paths with the VM relocated by exactly 16 bytes."""
from pathlib import Path
import re
import sys


def verify(left, right):
    count = 0
    for before, after in zip(left.read_text().splitlines(), right.read_text().splitlines(), strict=True):
        if before.startswith(("ADD ", "FORLOOP ")):
            if before != after:
                raise ValueError(before)
            continue
        pc, op, args = before.split(maxsplit=2)
        dest, new_op, new_args = after.split(maxsplit=2)
        if op.startswith("j") and re.fullmatch("[0-9a-f]+", args):
            args = f"{int(args, 16) + 16:x}"
        args = re.sub(r"rip\+0x([0-9a-f]+)", lambda m: f"rip+0x{int(m[1], 16)-16:x}", args)
        if (int(pc, 16)+16, op, args) != (int(dest, 16), new_op, new_args):
            raise ValueError((before, after))
        count += 1
    if count == 0:
        raise ValueError("empty trace")
    print(left.name, right.name, count)


if __name__ == "__main__":
    for prefix in sys.argv[1:]:
        for case in ("int", "float"):
            verify(Path(f"{prefix}-16-{case}.txt"), Path(f"{prefix}-32-{case}.txt"))
