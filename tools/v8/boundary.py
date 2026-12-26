"""Matched inputs, external child CPU seconds. Linux, one process per sample."""
import csv, os, random, resource, subprocess as sp, sys
from pathlib import Path

root,luac,c,v,r=map(Path,sys.argv[1:6])
source=(Path(__file__).resolve().parents[2]/'benchmarks/lua-suite/cases.lua').read_text()
hosts=dict(C=c,V=v,R=r,rep=v)
jobs={}
for k,f in dict(kind='type',constant='function(x) return "number" end',
                abs='math.abs',identity='function(x) return x end').items():
    jobs[k]=(350000,f'local f={f}\nlocal x; for i=1,N do x=f(i) end print(x)')
for k in ('motion','ast','pool','behavior','scheduler'):
    jobs[k]=(70,"local case,reps='"+k+"',N\n"+source)
if "--long" in sys.argv:
    jobs={k:(1400000 if k!="ast" else 700,s) for k,(_,s) in jobs.items() if k in ("kind","constant","ast")}
for k,(n,s) in jobs.items():
    for size in (n,2*n):
        path=root/f'{k}{size}.bin'
        sp.run([luac,'-s','-o',path,'-'],input=f'local N={size}\n'+s,text=True,check=True)
def clock():
    t=resource.getrusage(resource.RUSAGE_CHILDREN)
    return t.ru_utime+t.ru_stime
out=csv.writer(sys.stdout)
out.writerow('cpu round case host n seconds'.split())
checks={}
for cpu in (2,3):
    os.sched_setaffinity(0,{cpu})
    rng=random.Random(810+cpu)
    for i in range(-1,20 if "--long" in sys.argv else 10):
        for k in rng.sample(list(jobs),len(jobs)):
            n=jobs[k][0]
            for h in rng.sample(list(hosts),len(hosts)):
                for size in rng.sample([n,2*n],2):
                    start=clock()
                    p=sp.run([hosts[h],root/f'{k}{size}.bin'],capture_output=True,check=True,timeout=20)
                    dt=clock()-start
                    check=p.stdout.split()
                    if k in ('kind','constant','abs','identity'):
                        assert check==([b'number'] if k in ('kind','constant') else [str(size).encode()])
                    else:
                        assert len(check)==3 and checks.setdefault((k,size),check[:2])==check[:2]
                    if p.stderr or dt<=0: raise ValueError((k,h,p.stderr))
                    out.writerow([cpu,i,k,h,size,dt])
            sys.stdout.flush()
