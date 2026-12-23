"""Record the two dominant paths of the short loop used for the layout control."""
import argparse
from pathlib import Path
import subprocess
import tempfile

from base_ir import disassemble, trace_segments
from v6_loop_dependencies import BODY


def record(luac, lackey, host, prefix, bias):
    ins = disassemble(host)
    with tempfile.TemporaryDirectory() as temp:
        for case, start in (("int", "0"), ("float", "0.5")):
            body = ("local function test(...)\n" + BODY.replace("SOURCE", "x")
                    + f"\nend\nprint(math.tointeger(2*test({start},{start},24)))")
            chunk = Path(temp) / (case + ".lc")
            subprocess.run([luac, "-o", chunk, "-"], input=body, text=True, check=True)
            paths = trace_segments(lackey, host, chunk, ins, bias, 600 + (case == "float"))
            with open(f"{prefix}-{case}.txt", "w") as out:
                for freq, op in ((24, "ADD"), (23, "FORLOOP")):
                    path, = [p for p, n in paths.items() if n == freq]
                    print(op, len(path), file=out)
                    for pc in path:
                        _, mnemonic, operands = ins[pc]
                        text = operands.split("<", 1)[0].strip()
                        print(f"{pc:x} {mnemonic:7} {text}".rstrip(), file=out)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("luac", type=Path)
    parser.add_argument("lackey", type=Path)
    parser.add_argument("host", type=Path)
    parser.add_argument("prefix", type=Path)
    parser.add_argument("--bias", type=lambda s: int(s, 0), default=0x4800000)
    args = parser.parse_args()
    record(args.luac.resolve(), args.lackey.resolve(), args.host.resolve(), args.prefix, args.bias)
