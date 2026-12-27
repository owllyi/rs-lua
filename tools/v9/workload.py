"""Factorial workload controls. No interpreter changes. Linux, official luac first."""
import csv, os, random, subprocess as sp, sys
from pathlib import Path

luac, c, full, folder, mode = sys.argv[1:]
root = Path(folder)
suite = Path("benchmarks/lua-suite/cases.lua").read_text()
hosts = dict(c=c, full=full)

def program(name, mask, count):
    s = suite.split("function cases."+name+"(seed)",1)[1].split("\nend\n",1)[0]
    if name == "pool":
        if mask & 1:
            s = s.replace("local r=pool[k] or {}", "local r=pool[k] or {0,0}").replace("r.id","r[1]").replace("r.v","r[2]")
        if mask & 2:
            init = "{0,0}" if mask & 1 else "{}"
            s = s.replace("    pool[k]=r\n","").replace("local r=pool[k] or "+init,
                "local r=pool[k]\n    if not r then r="+init+" pool[k]=r end")
        if mask & 4:
            s = s.replace("=seed*i","=v").replace("    local k=", "    local v=seed*i\n    local k=")
            s = s.replace("s=s+r.id+r.v","s=s+i+v").replace("s=s+r[1]+r[2]","s=s+i+v")
    else:
        if mask & 1:
            s = s.replace("hp=500+i,armor=i%13,energy=seed%25","500+i,i%13,seed%25")
            for j,key in enumerate(["hp","armor","energy"],1):
                s=s.replace("."+key,f"[{j}]")
        if mask & 2:
            s=s.replace("for i,u in ipairs(units) do","for i=1,128 do local u=units[i]")
        if mask & 4:
            for x,y in [("t.hp","t.armor"),("t[1]","t[2]")]:
                s=s.replace(f"{x}=math.max(0,{x}-20+{y})",f"local v={x}-20+{y} if v<0 then v=0 end {x}=v")
    return f"""local function work(seed){s}
end
local start=os.clock()
local v=0
for i=1,{count} do v=v+work(17+i%7) end
print(v,string.format("%.6f",os.clock()-start))
"""

writer=csv.writer(sys.stdout)
checks={}
for n in ["pool","combat"]:
    for reps in ([1,8] if mode=="ir" else [420 if n=="pool" else 120]):
        for mask in range(8):
            sp.run([luac,"-s","-o",str(root/f"{n}{mask}.luac"),"-"],input=program(n,mask,reps),text=True,check=True)
        for cpu in ([1] if mode=="ir" else [1,2]):
            os.sched_setaffinity(0,{cpu})
            for j in range(1 if mode=="ir" else 8):
                order=list(range(8))
                random.Random(943+j).shuffle(order)
                for m in order:
                    path=root/f"{n}{m}.luac"
                    for h in list(hosts)[::1 if (m+j)%2 else -1]:
                        cmd=[hosts[h],"-E",str(path)]
                        if mode=="ir":
                            cmd=["valgrind","-q","--tool=cachegrind","--cachegrind-out-file="+str(root/"trace"),*cmd]
                        v,t=sp.check_output(cmd,text=True,timeout=60).split()
                        assert checks.setdefault((n,reps),v)==v
                        if mode=="ir":
                            t=int((root/"trace").read_text().split("summary:")[-1])
                        writer.writerow([n,reps,cpu,j,m,h,v,t])
                        sys.stdout.flush()
