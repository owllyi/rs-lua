import csv,subprocess,random,os,time
bins=dict(c='/tmp/v5-78/c1',r='/tmp/v5-615base/trial',a='/tmp/v5-615base/trial')
cases='zero each batch pass lua'.split()
if __name__=='__main__':
 os.sched_setaffinity(0,{3})
 with open('repeat.csv','x') as s:
  w=csv.writer(s);w.writerow('seed round case role n ns wall result'.split())
  for seed in (6131,6132):
   rng=random.Random(seed)
   for i in range(12):
    for k in rng.sample(cases,len(cases)):
     n=1200000 if k in ("pass","lua") else 240000
     for b in rng.sample(list(bins),3):
      t=time.perf_counter_ns()
      dt,v=subprocess.check_output([bins[b],'-E','probe.lc',k,str(n)]).split()
      w.writerow([seed,i,k,b,n,float(dt)*1e9/n,time.perf_counter_ns()-t,int(v)])
    s.flush()
