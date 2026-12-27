"""Replay complete core cases using the work counts of a prior normal run."""
import csv,os,subprocess,sys,tempfile
from pathlib import Path

exe,reader,timing=sys.argv[1:]
source=(Path(__file__).resolve().parents[2]/'benchmarks/lua-suite/cases.lua').read_text()
seen=set()
with tempfile.TemporaryDirectory() as d,open(timing) as records:
    path=Path(d)/'flow'
    for r in csv.DictReader(records):
        k=r['case']
        if k in seen: continue
        seen.add(k)
        if not k.isalpha():raise ValueError(k)
        data=f"local case,reps='{k}',{int(r['reps'])}\n"+source
        result=subprocess.run([exe,'-E','-'],input=data,text=True,check=True,
                              capture_output=True,env=dict(os.environ,FLOW=str(path)))
        if result.stdout.split()[:2]!=[r['warm'],r['checksum']]: raise ValueError(k)
        env=os.environ.copy()
        if k in ('closure','behavior','combat','join','motion') and 'CUTS' in env:
            env['CUTS']=str(Path(env['CUTS'])/k)
        else:
            env.pop('CUTS',None)
        for line in subprocess.check_output([reader,path],text=True,env=env).splitlines():
            print(k,line,flush=True)
        path.unlink()
