"""Time the isolated computation only, after key initialization."""
import csv,os,random,statistics,subprocess,sys
from pathlib import Path
root=Path(sys.argv[1])
scalar="--scalar" in sys.argv
out=csv.writer(sys.stdout)
out.writerow(['cpu','round','kind','host','seed','sum','ns_per_tag'])
for cpu in (2,3):
    os.sched_setaffinity(0,{cpu})
    rng=random.Random(820+cpu)
    for kind in (['fixed','mixed'] if scalar else ['fixed','mixed','all']):
        data={}
        for i in range(-1,20 if scalar else 10):
            seed=str(rng.getrandbits(32))
            checksum=set()
            for h in rng.sample(['C','base','cached','repeat'],4):
                args=[root/('chash' if h=='C' else ('scalar' if scalar else 'hash')),seed,kind,'2000' if scalar else '1200']
                if h!='C': args.append('base' if h=='repeat' else h)
                result,ns=subprocess.check_output(args,text=True,timeout=10).split()
                checksum.add(result)
                data[h,i]=int(ns)/(4096*1200)
                out.writerow([cpu,i,kind,h,seed,result,data[h,i]])
            if len(checksum)!=1: raise ValueError((kind,seed))
        print(cpu,kind,*[round(statistics.median(data[h,i] for i in range(20 if scalar else 10)),3)
              for h in ['C','base','cached','repeat']],
              *[round(statistics.median(data[h,i]/data['base',i] for i in range(20 if scalar else 10)),3)
              for h in ['cached','repeat']],file=sys.stderr)
