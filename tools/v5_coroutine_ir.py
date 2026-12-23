"""Compare marginal Callgrind instructions for shared Lua coroutine bytecode."""
import argparse
from pathlib import Path
import subprocess
import tempfile

SOURCE = """local n=tonumber(arg[1])
local resume,yield=coroutine.resume,coroutine.yield
local co=coroutine.create(function()
 for j=1,n do yield({result}) end
 return 42
end)
for i=1,n do resume(co{argument}) end
assert(select(2,resume(co))==42)
"""


def measure(wrapper, host, chunk, output, count):
    subprocess.run(["bash", wrapper, output, host, "-E", chunk, str(count)],
                   check=True, timeout=120)
    with output.open() as stream:
        for line in stream:
            if line.startswith("events:") and line.split()[1:] != ["Ir"]:
                raise ValueError(line)
            if line.startswith("summary:"):
                return int(line.split()[1])
    raise ValueError("Missing Callgrind summary")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("luac", "reference", "candidate", "wrapper"):
        parser.add_argument(name, type=Path)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as directory:
        root = Path(directory)
        source, chunk = root / "test.lua", root / "test.lc"
        for label, argument, result in (("empty", "", ""), ("arg", ",i", ""),
                                        ("ret", "", "j"), ("both", ",i", "j")):
            source.write_text(SOURCE.format(argument=argument, result=result))
            subprocess.run([args.luac, "-o", chunk, source], check=True)
            costs = []
            for host in (args.reference, args.candidate):
                low, high = (measure(args.wrapper, host, chunk, root / "profile", n)
                             for n in (100, 10100))
                costs.append((high - low) / 10000)
            print(label, *costs, flush=True)


if __name__ == "__main__":
    main()
