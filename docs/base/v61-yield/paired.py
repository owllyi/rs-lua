from run import *
os.sched_setaffinity(0,{2})
with open('paired.csv','x') as s:
 w=csv.writer(s);w.writerow('seed round case role sub n ns'.split())
 for seed in (6151,6152):
  rng=random.Random(seed)
  for i in range(12):
   for sub in range(7):
    for k in rng.sample(['each','batch','zero'],3):
     for h in rng.sample(list(bins),3):
      n=40000
      v=subprocess.check_output([bins[h],'-E','probe.lc',k,str(n)]).split()
      w.writerow([seed,i,k,h,sub,n,float(v[0])*1e9/n])
   s.flush()
