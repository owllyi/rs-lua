from run import *
os.sched_setaffinity(0,{3})
with open('modes.csv','x') as s:
 w=csv.writer(s);w.writerow('seed round case role n ns wall result'.split())
 for seed in (6141,6142):
  rng=random.Random(seed)
  for i in range(12):
   for k in rng.sample(['zero','out','lua','native','abs','pass','global','each','batch'],9):
    n=800000 if k in ('lua','native','abs','pass','batch') else 120000
    roles=['full','full2'] if k=='pass' else ['full','full2','rust-api']
    for b in rng.sample(roles,len(roles)):
     t=time.perf_counter_ns()
     dt,v=subprocess.check_output(['/tmp/v61host/'+b.rstrip('2'),k,str(n)]).split()
     w.writerow([seed,i,k,b,n,float(dt)*1e9/n,time.perf_counter_ns()-t,int(v)])
   s.flush()
