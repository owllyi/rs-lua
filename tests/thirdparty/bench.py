"""Run from the extracted, verified LuaRocks directory used by run.py."""
import csv
import hashlib
import struct
import itertools
import os
from pathlib import Path
import statistics
import subprocess
import sys
import tempfile

from runner import restrict, setup

from fixture import JSON, fixed_decode, event_stages

# Write the exact input frames only after the timer has stopped. Comparing
# table contents alone would miss a different key order in the encoded bytes.
REPORT_FRAMES = """
assert(#events == 96)
for _,data in ipairs(events) do
  io.write(string.pack(">I4", #data), data)
end
"""


def payload_size(data):
    offset = 0
    for _ in range(96):
        (size,) = struct.unpack_from(">I", data, offset)
        if not size or offset + 4 + size > len(data):
            raise ValueError("incomplete JSON frame")
        offset += 4 + size
    if offset != len(data):
        raise ValueError("extra benchmark output")
    return offset - 4 * 96


B64 = """
local raw=("Lua-5.5\\0\\255"):rep(256)
local function work()
  local out=m.decode(m.encode(raw))
  assert(out==raw)
  return #out
end
"""
SEMVER = """
local function work()
  local count=0
  for i=1,25 do
    if m("1."..i..".2") < m("2.0.1") then count=count+1 end
  end
  assert(count==25)
  return count
end
"""
jobs = {"dkjson":(JSON,30), "json.lua":(JSON,30), "lunajson":(JSON,30),
        "lua-cjson":(JSON,120), "base64":(B64,50), "semver":(SEMVER,70)}
seeded = sys.argv[1:2] == ["--seeded"]
if seeded:
    sys.argv.pop(1)
    if len(sys.argv) != 5 or sys.argv[-1] != "--pipeline":
        raise SystemExit("bench.py --seeded C_HOST BEFORE_HOST AFTER_HOST --pipeline")
if sys.argv[-1]=="--pipeline":
    sys.argv.pop()
    pipeline = Path(__file__).with_name("pipeline.lua").read_text()
    jobs = {pkg+"/pipeline": (pipeline, 25) for pkg,(src,_) in jobs.items() if src==JSON}
elif sys.argv[-1]=="--events":
    sys.argv.pop()
    stages = event_stages(Path(__file__).with_name("pipeline.lua").read_text())
    jobs = {pkg+"/"+stage: (script, 25) for pkg,(src,_) in jobs.items() if src==JSON
            for stage,script in stages.items()}
elif sys.argv[-1]=="--fixed":
    sys.argv.pop()
    fixed = fixed_decode()
    jobs = {pkg+"/fixed": (fixed, reps) for pkg,(src,reps) in jobs.items() if src==JSON}
elif sys.argv[-1]=="--split":
    sys.argv.pop()
    split={}
    for pkg,(source,reps) in jobs.items():
        if source==SEMVER:
            continue
        arg="raw" if source==B64 else "rows"
        expr=f"m.encode({arg})"
        prefix,body=source.split("local function work()")
        prepare=prefix+f"local payload={expr}\n"
        decode=prepare+"local function work()"+body.replace(expr,"payload")
        split[pkg+"/encode"]=(decode+"work()\n"+f"""
local function work()
  local out={expr}
  assert(#out==#payload)
  return #out
end
""", reps)
        split[pkg+"/decode"]=(decode,reps)
    jobs=split
profile = len(sys.argv)==4 and sys.argv[1]=="--profile"
if profile:
    sys.argv.pop(1)
elif len(sys.argv) not in (4,5):
    raise SystemExit("bench.py OFFICIAL [REFERENCE] BEFORE AFTER [--split|--fixed|--pipeline|--events]")
paths = [Path(x).resolve(strict=True) for x in sys.argv[1:]]
patterns = {line.split()[0]:line.split()[1] for line in
            Path(__file__).with_name("cases").read_text().splitlines()}
allowed = os.sched_getaffinity(0)
os.sched_setaffinity(0, {1 if 1 in allowed else min(allowed)})
writer=csv.writer(sys.stdout,lineterminator="\n")
columns = ["c","reference","before","after"] if len(paths)==4 else ["c","before","after"]
if profile:
    writer.writerow(["package","reps","kind","name","warm","full","delta","checksum"])
else:
    writer.writerow(["package","round",*columns,"checksum"] +
                    (["seed", "bytes", "payload_sha256"] if seeded else []))
orders = list(itertools.permutations(range(len(paths))))
# Warm every executable in every position, then balance all measured orders.
warmup = orders if len(paths)==3 else [tuple((i+j)%4 for j in range(4)) for i in range(4)]
schedule = warmup + orders * (2 if len(paths)==3 else 1)
for pkg,(source,reps) in jobs.items():
    if not profile:
        reps *= int(os.environ.get("LUA_BENCH_SCALE", "1"))
        if reps <= 0:
            raise ValueError("LUA_BENCH_SCALE must be positive")
    module=pkg.split("/")[0]
    script=setup(module,patterns[module])+";"+source+f"""
work()
collectgarbage()
local sum=0
local begin=os.clock()
for i=1,{reps} do sum=sum+work() end
print(os.clock()-begin,sum)
"""
    if seeded:
        script += REPORT_FRAMES
    if profile:
        records=[]
        for count in (0,reps):
            code=script.replace(f"for i=1,{reps} do sum=",f"for i=1,{count} do sum=")
            checks=[]
            counters={}
            for index,path in enumerate(paths):
                with tempfile.TemporaryDirectory(dir=".") as tmp:
                    result=subprocess.run([path,"-E","-e",code],cwd=tmp,
                        env={"LC_ALL":"C"},stdin=subprocess.DEVNULL,capture_output=True,
                        timeout=10,preexec_fn=restrict,check=True)
                checks.append(int(float(result.stdout.split()[1])))
                for line in result.stderr.decode().splitlines():
                    if not index or not line.startswith("vm,"):
                        raise RuntimeError(line)
                    _,kind,name,value=line.split(",")
                    counters[kind,name]=int(value)
            if checks[0]!=checks[1] or not counters or bool(count)!=bool(checks[0]):
                raise RuntimeError((pkg,count,checks))
            if counters.get(("event","GeneralC"),0)!=sum(counters.get(("event",reason),0)
                    for reason in ("MultiC","HookC","CallableC","StackC","OtherC")):
                raise RuntimeError("inconsistent C call counters")
            for op, reasons in (
                ("CALL", ("PrefixCallGuard", "PrefixCallLua", "PrefixCallHost", "PrefixCallOther")),
                ("TAILCALL", ("PrefixTailLua", "PrefixTailOther")),
                ("JMP", ("PrefixJumpForward", "PrefixJumpBack")),
            ):
                stops = counters.get(("prefix_stop", op), 0)
                if stops != sum(counters.get(("event", reason), 0) for reason in reasons):
                    raise RuntimeError(f"inconsistent {op} prefix counters for {pkg}")
            records.append(counters)
        warm,full=records
        for key in sorted(warm.keys()|full.keys()):
            a,b=warm.get(key,0),full.get(key,0)
            writer.writerow([pkg,reps,*key,a,b,b-a,checks[0]])
        continue
    samples=[]
    for n,order in enumerate(schedule):
        times=[0.0]*len(paths)
        checks=set()
        payloads=set()
        seed=((n-len(warmup)) * 0x9e3779b9) & 0xffffffff
        for j in order:
            with tempfile.TemporaryDirectory(dir=".") as tmp:
                command = [paths[j],str(seed)] if seeded else [paths[j],"-E","-e",script]
                r=subprocess.run(command,cwd=tmp,env={"LC_ALL":"C"},
                    input=script.encode() if seeded else None,
                    stdin=None if seeded else subprocess.DEVNULL,
                    capture_output=True,timeout=10,preexec_fn=restrict)
                if r.returncode or r.stderr:
                    raise RuntimeError((pkg,j,r.returncode,r.stderr))
                if seeded:
                    header, _, data = r.stdout.partition(b"\n")
                    seconds, value = header.split()
                    payloads.add(data)
                else:
                    seconds,value=r.stdout.split()
                times[j]=float(seconds)
                checks.add(int(float(value)))
        if len(checks)!=1 or min(times)<=0:
            raise RuntimeError((pkg,checks,times))
        details = []
        if seeded:
            if len(payloads) != 1:
                raise RuntimeError((pkg, seed, "encoded JSON inputs differ"))
            data = payloads.pop()
            details = [seed, payload_size(data), hashlib.sha256(data).hexdigest()]
        if n>=len(warmup):
            writer.writerow([pkg,n+1-len(warmup),*times,checks.pop(),*details])
            samples.append(times)
    print(pkg, *(f"new/{label}={statistics.median(row[-1]/row[i] for row in samples):.3f}"
                 for i,label in enumerate(columns[:-1])), file=sys.stderr,flush=True)
