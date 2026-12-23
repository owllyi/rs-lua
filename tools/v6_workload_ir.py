"""Attribute differential Callgrind Ir by symbol on the V5 Linux x86-64 fixtures."""
import argparse
from collections import Counter
import csv
from pathlib import Path
import subprocess
import sys
import tempfile

from base_ir import disassemble, flat_costs
from v5_matrix import pipelines


def profile(wrapper, host, source, out, n):
    script = source.replace("BATCH_COUNT", str(n))
    proc = subprocess.run(["bash", wrapper, out, host, "-E", "-e", script],
                          capture_output=True, timeout=180, cwd=out.parent)
    if proc.returncode:
        raise RuntimeError(proc.stderr[-1000:])
    lines = out.read_text().splitlines()
    if 'events: Ir' not in lines:
        raise ValueError("Expected Ir only")
    total, = [int(line.split()[1]) for line in lines if line.startswith('totals:')]
    return proc.stdout.split()[-1], flat_costs(out, total)


def group(symbol):
    if not symbol:
        return "other"
    if symbol == "luaV_execute" or symbol.endswith("::execute::luaV_execute"):
        return "execute"
    return "remaining"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for key in ("pack", "wrapper", "c", "v5"):
        parser.add_argument(key, type=Path)
    args = parser.parse_args()
    scripts = pipelines(args.pack.resolve())
    inputs = {"coroutine": (100, 10100, """
local n=BATCH_COUNT
local co=coroutine.create(function()
  for j=1,n do coroutine.yield(j) end
end)
local sum=0
for i=1,n do
  local ok,v=coroutine.resume(co)
  assert(ok and v==i)
  sum=sum+v
end
assert(coroutine.resume(co) and coroutine.status(co)=="dead")
assert(sum==n*(n+1)/2)
print(sum)
""")}
    for case in ("json.lua", "dkjson", "lunajson"):
        if scripts[case].count("for i=1,25 do") != 1:
            raise ValueError("Unexpected pipeline")
        inputs[case] = (1, 6, scripts[case].replace("for i=1,25 do", "for i=1,BATCH_COUNT do"))
    writer = csv.writer(sys.stdout, lineterminator="\n")
    writer.writerow(["host", "case", "rep", "delta_n", "execute", "remaining", "other", "total"])
    expected = {}
    with tempfile.TemporaryDirectory() as tmp:
        out = Path(tmp) / "profile"
        for host in ("c", "v5"):
            binary = getattr(args, host).resolve()
            ins = disassemble(binary)
            for case, (low, high, script) in inputs.items():
                for rep in (1, 2):
                    delta = Counter()
                    symbols = Counter()
                    for n, sign in ((low, -1), (high, 1)):
                        answer, costs = profile(args.wrapper.resolve(), binary, script, out, n)
                        if expected.setdefault((case, n), answer) != answer:
                            raise ValueError((case, n, answer))
                        for pc, count in costs.items():
                            name = ins.get(pc, (None,))[0]
                            key = group(name)
                            delta[key] += sign * count
                            if key == "remaining":
                                symbols[name] += sign * count
                    if delta["execute"] <= 0 or delta.total() <= 0:
                        raise ValueError("Check executable offsets and symbol names")
                    writer.writerow([host, case, rep, high-low, delta["execute"],
                                     delta["remaining"], delta["other"], delta.total()])
                    for name, count in symbols.most_common(12):
                        print(host, case, rep, count, name, file=sys.stderr, sep="\t")
                    sys.stdout.flush()


if __name__ == "__main__":
    main()
