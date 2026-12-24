import csv,subprocess,random,os,time
bins=dict(c='/tmp/v5-78/c1',r='/tmp/v5-615base/trial',a='/tmp/v5-615base/trial')
cases='lua abs pass copy empty none zero in out both many global assert batch each'.split()
if __name__=='__main__':
 os.sched_setaffinity(0,{3})
 with open('samples.csv','x') as s:
  w=csv.writer(s);w.writerow('seed round case role n ns wall result'.split())
  for seed in (6121,6122):
   rng=random.Random(seed)
   for i in range(12):
    for k in rng.sample(cases,len(cases)):
     n=480000 if k in cases[:6] or k=='batch' else 80000
     for b in rng.sample(list(bins),3):
      t=time.perf_counter_ns()
      dt,v=subprocess.check_output([bins[b],'-E','probe.lc',k,str(n)]).split()
      w.writerow([seed,i,k,b,n,float(dt)*1e9/n,time.perf_counter_ns()-t,int(v)])
    s.flush()
