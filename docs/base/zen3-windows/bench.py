"""From a clean rs-lua repo root, after tools/msvc.cmd compare."""
import csv, ctypes, hashlib, os, random, statistics, subprocess, sys
from pathlib import Path

out = Path("target/msvc")
src = Path(os.environ["LUA_SRC"])
luac = src / ("luac.exe" if os.name == "nt" else "luac")
cases = {
    "p01": (Path("tests/lua/p01.lua").read_text(), 200000010000000, 20000000),
    "p06": (Path("tests/lua/p06.lua").read_text(), 32213237760, 60*32768),
    "xor": ("local x=0 for i=1,8000000 do x=x~i end return x", 8000000, 8000000),
    "float": ("local x=0.0 for i=1.0,2000000.0,1.0 do x=x+i end return math.tointeger(x)", 2000001000000, 2000000)
}
def make(folder, name, count):
    code, value, loops = cases[name]
    script = folder / (name + ".lua")
    file = script.with_suffix(".luac")
    script.write_text("local function work()\n"+code+"\nend\nlocal a\nfor r=1,"+str(count)+
                      " do a=work() assert(a=="+str(value)+") end\nreturn a\n", encoding="ascii")
    subprocess.run([luac,"-s","-o",file,script],check=True)
    script.with_suffix(".listing").write_bytes(subprocess.check_output([luac,"-l","-p",file]))
    return file
def pin(cpu):
    if os.name!="nt" or not 0<=cpu<64: raise ValueError("Windows x64 CPU number required")
    k=ctypes.WinDLL("kernel32",use_last_error=True)
    k.GetCurrentProcess.restype=ctypes.c_void_p
    k.SetProcessAffinityMask.argtypes=[ctypes.c_void_p,ctypes.c_size_t]
    if not k.SetProcessAffinityMask(k.GetCurrentProcess(),1<<cpu):
        raise ctypes.WinError(ctypes.get_last_error())
def run(host,name,image):
    result,ns=subprocess.check_output([host,image],text=True,timeout=180).split()
    if result!="i"+str(cases[name][1]) or int(ns)<=0: raise ValueError((host,name,result,ns))
    return int(ns)
def main():
    if sys.argv[1]=="smoke":
        import tempfile
        with tempfile.TemporaryDirectory() as tmp:
            for name in cases:
                image=make(Path(tmp),name,2)
                for exe in sys.argv[2:]:
                    subprocess.run([exe,"-E","-e","assert(loadfile(arg[1]))()", "-",image],
                                   check=True,stdin=subprocess.DEVNULL)
        return
    cpu=int(sys.argv[1])
    pin(cpu)
    folder=Path(sys.argv[2])
    folder.mkdir(parents=True,exist_ok=False)
    hosts={"official":out/"official.exe","full":out/"full.exe"}
    if len(sys.argv)>3: hosts["variant"]=Path(sys.argv[3])
    def digest(file): return hashlib.sha256(file.read_bytes()).hexdigest()
    with (folder/"hashes.txt").open("w") as f:
        for h,path in list(hosts.items())+[("luac",luac)]: print(h,digest(path),file=f)
    rng=random.Random(580000+cpu)
    with (folder/"timing.csv").open("w",newline="") as f:
        w=csv.writer(f)
        w.writerow(["cpu","case","round","order","host","repeat","inner_iterations","result","ns","sha256"])
        for name,(_,value,loops) in cases.items():
            first=make(folder,name,1)
            ref=statistics.median(run(hosts["official"],name,first) for _ in range(3))
            count=max(1,min(500,round(300000000/ref)))
            image=make(folder,name,count)
            sha=digest(image)
            samples={h:[] for h in hosts}
            for n in range(-2,12):
                for order,h in enumerate(rng.sample(list(hosts),len(hosts))):
                    ns=run(hosts[h],name,image)
                    if n>=0:
                        samples[h].append(ns)
                        w.writerow([cpu,name,n,order,h,count,loops*count,value,ns,sha])
                f.flush()
            for h in hosts:
                ratios=[a/b for a,b in zip(samples[h],samples["official"])]
                print(name,h,"vs C",round(statistics.median(ratios),4),"faster",sum(r<1 for r in ratios),"/12")
            longdir=folder/"pmu"
            longdir.mkdir(exist_ok=True)
            reps=max(1,min(30000,round(15000000000/ref)))
            longfile=make(longdir,name,reps)
            for h,host in hosts.items():
                print("PMU",name,h,"seconds",run(host,name,longfile)/1e9,"iterations",loops*reps,flush=True)
if __name__=="__main__": main()
