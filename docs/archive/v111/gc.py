import csv,os,random,statistics,subprocess
rng=random.Random(731)
with open('data/gc.csv','w') as f:
 w=csv.writer(f)
 w.writerow(['cpu','mode','round','role','seconds','retained_KiB'])
 for cpu in [2,3]:
  os.sched_setaffinity(0,{cpu})
  for mode in ['incremental','generational']:
   values={k:[] for k in ['base','mem','repeat']}
   for r in range(10):
    for k in rng.sample(list(values),3):
     exe='bin/'+('base' if k=='repeat' else k)
     sec,kib=subprocess.check_output([exe,'-E',os.environ['R']+'/tests/gc_short_tables.lua',mode,'record'],text=True).split()
     values[k].append(float(sec))
     w.writerow([cpu,mode,r,k,sec,kib])
   print(cpu,mode,*[round(statistics.median(a/b for a,b in zip(values[k],values['base'])),4) for k in ['mem','repeat']])
