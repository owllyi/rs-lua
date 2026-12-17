"""Run from the repository root via tools/msvc.cmd compare."""
import csv
import os
from pathlib import Path
from statistics import median
import subprocess

out = Path("target/msvc")
compiler = Path(os.environ["LUA_SRC"]) / "luac.exe"
engines = ["official", "rust", "c", "full"]
cases = {f"p{i:02}": Path(f"tests/lua/p{i:02}.lua") for i in range(1, 17)}
for mode in ("incremental", "generational"):
    path = out / (mode + ".lua")
    path.write_text(f"""collectgarbage('{mode}')
local n=0
for i=1,300000 do local t={{i,i+1}}; n=n+t[2] end
return n""")
    cases[mode] = path
cases["coroutine"] = out / "coroutine.lua"
cases["coroutine"].write_text("""local n=0
for i=1,50000 do
  local c=coroutine.create(function(x) coroutine.yield(x); return x+1 end)
  local ok,v=coroutine.resume(c,i); assert(ok and v==i)
  local done,r=coroutine.resume(c); assert(done and r==i+1); n=n+r
end
return n""")

with (out / "comparison.csv").open("w", newline="") as stream:
    writer = csv.writer(stream)
    writer.writerow(["case", "round", "result", *[e+"_ns" for e in engines]])
    for name, source in cases.items():
        image = out / (name + ".luac")
        subprocess.run([compiler, "-s", "-o", image, source], check=True)
        samples = []
        expected = None
        for i in range(-2, 12):
            times = {}
            k = i % len(engines)
            for e in engines[k:] + engines[:k]:
                result, ns = subprocess.check_output(
                    [out / (e+".exe"), image], text=True, timeout=60).split()
                if expected is None:
                    expected = result
                if result != expected:
                    raise ValueError((name, e, result, expected))
                times[e] = int(ns)
            if i >= 0:
                row = [times[e] for e in engines]
                writer.writerow([name, i+1, expected, *row])
                samples.append(row)
        stream.flush()
        print(name, *(round(median(col)/1e6, 4) for col in zip(*samples)), flush=True)
