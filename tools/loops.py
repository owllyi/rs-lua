"""Cross-check numeric and table loops in C and the normal Rust host VM."""
import random
import subprocess
import sys
from pathlib import Path

rng = random.Random(551)
compiler = sys.argv[1]
work = Path("target/loops")
work.mkdir(exist_ok=True)
file = work / "case.lua"
binary = work / "case.luac"
names = ["a", "b", "c", "d"]
counts = (0, 1, 31, 32, 33, 34, 97, 1017)
lengths = (1, 2, 4, 17, 32, 33)
count = 0


def compare(source, mode="host"):
    file.write_text(source)
    subprocess.run([compiler, "-s", "-o", binary, file], check=True)
    actual = [subprocess.check_output([f"target/bc/runtime-{engine}", binary, mode],
                                      timeout=5, text=True).split()[0]
              for engine in ("c", "rs")]
    if actual[0] != actual[1]:
        raise SystemExit(f"{actual} differ for {file.read_text()}")


for total in counts:
    for length in lengths:
        for step in [-17, -1, 1, 13]:
            start = rng.randint(-10000, 10000)
            end = start + (total - 1) * step
            body = ["local a,b,c,d=9223372036854775807,-21,3,17",
                    f"for i={start},{end},{step} do"]
            for j in range(length):
                dest = rng.choice(names)
                lhs, rhs = rng.choices(names + ["i"], k=2)
                body.append(f"  {dest}={lhs}+{rhs}")
            body.extend(["end", "return a+b+c+d"])
            compare("\n".join(body))
            count += 1
print(f"{count} generated loops, C and Rust integer results match")

more = 0
for total in counts:
    for step in (-1, 1):
        start, end = (total, 1) if step == -1 else (1, total)
        loop = f"for i={start},{end},{step} do"
        for init, body in [
                ("0.25,0", "x=x+i"),
                ("0.25,0", "x=i+x"),
                ("0.25,1.125", "x=x+y"),
                ("9007199254740993,0.25", "x=x+y"),
                ("9223372036854775807,-0.125", "x=x+i; x=x+y"),
                ("0,0.5", "x=x+y; y=x+i"),
                ("0.125,0", "local z=x+i; x=z+y")]:
            compare(f"local x,y={init}; {loop} {body} end; return x")
            more += 1
        prefix = f"local t={{}}; for j=1,{total} do t[j]=j end; local x=0.5;"
        for mutation in ("", "t[2]=0.5;", "t[33]=-0.25;"):
            compare(f"{prefix} {mutation} {loop} x=x+t[i] end; return x")
            more += 1
        # A hole cannot be treated as the integer zero, even for a discarded load.
        compare(f"{prefix} t[2]=nil; {loop} local z=t[i]; x=x+i end; return x")
        more += 1
print(f"{more} mixed numeric, array and fallback cases match exactly")

leaf_cases = 0
for op in ("+", "-", "*", "%", "^", "/", "//", "&", "|", "~", "<<", ">>"):
    for args in ("-15,3", "3.0,-1", "9223372036854775807,2", "-7,3,9"):
        for expr in (f"x {op} y", f"y {op} x"):
            compare(f"local function f(x,y) return {expr} end; local r=f({args}); return r")
            leaf_cases += 1
print(f"{leaf_cases} binary leaf calls and extra-argument fallbacks match")

# A float loop advances through repeated additions, even when the rounded
# estimate of its trip count differs from the actual number of iterations.
floating = 0
for control in ("0.125,12.875,0.125", "5.0,-2.0,-0.1", "-1.0,4.0,0.1",
                "0,8.0,0.25", "100,0,-1.0", "0.0,1e-295,1e-297",
                "0.0,0.01,0.25", "4.0,5.0,-0.1"):
    for body in ("x=x+i", "x=i+x; y=x+y", "local z=x+i; x=z+y"):
        compare(f"local x,y=0.125,1.25; for i={control} do {body} end; return x+y")
        floating += 1
print(f"{floating} floating-point induction cases match exactly")

# Check aliases, distinct read/write owners, calls, nil and type changes.
fields = 0
for control in ("1,100", "80,2,-1", "0.25,30,0.25"):
    for bindings in (
            "local a,b=t,t", "local a,b=t,u",
            "local a,b=setmetatable({},{__index=t,__newindex=t}),t",
            "local a,b=setmetatable({},{__index=t,__newindex=u}),u",
            "local m={__index=t,__newindex=t}; local z=setmetatable({},m);"
            "local a,b=setmetatable({},{__index=z,__newindex=z}),z",
            "local a,b=setmetatable({},{__index=function(o,k) return t[k] end,"
            "__newindex=function(o,k,v) u[k]=v; n=n+1 end}),u"):
        for body in ("a.x=i; x=x+b.x", "x=x+a.x; a.x=i; y=y+b.x",
                     "a.x=i; b.x=17; x=x+a.x+b.x", "a.x=a.x+i; b.y=b.x; x=x+a.y+b.y",
                     "a.z=i; x=x+b.z; a.z=2.75; y=y+b.z",
                     "a.x=0.25; y=y+a.x; a.x=8; x=x+b.x", "a.x=nil; a.x=i; y=y+a.x"):
            compare("local t,u={x=3,y=7,z=1.25},{x=22,y=57,z=1.75}; local x,y,n=0,0,0;"
                    f"{bindings}; for i={control} do {body} end;"
                    "return x+y+t.x+t.y+t.z+u.x+u.y+u.z+n", "meta")
            fields += 1
for size in (15, 31, 32, 33):
    init = ",".join(f"k{i}={i}" for i in range(size))
    body = ";".join(f"t.k{i}=i" for i in range(size))
    ret = "+".join(f"t.k{i}" for i in range(size))
    # Leave almost no spare register indices in this prototype.
    many = ",".join("0" for _ in range(242))
    compare(f"local t={{{init}}}; if false then f({many}) end; "
            f"for i=1,68 do {body} end; return {ret}")
    fields += 1
print(f"{fields} numeric fields, aliasing, delegation and fallback cases match")

# A load feeding an integer add can alias either operand or the destination.
fused = 0
for control in ("1,70", "70,1,-1"):
    for initial in ("0", "9223372036854775807", "0.125"):
        for body in ("x=x+t[i]", "x=t[i]+x", "local a=t[i]; x=a+a; y=y+a",
                     "x=t[i]; x=x+i", "x=t[i]+t[i]; y=x+y", "x=i; x=x+y",
                     "x=i; x=y+x", "x=7; x=x+x; y=x+y", "x=37; x=y+x"):
            compare("local t={}; for j=1,70 do t[j]=j*7 end; "
                    f"local x,y={initial},2; for i={control} do {body} end; return x+y")
            fused += 1
print(f"{fused} integer load, alias and fallback cases match")
