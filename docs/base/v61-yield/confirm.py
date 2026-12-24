from run import *
os.sched_setaffinity(0,{2})
with open('confirm.csv','x') as s:
 w=csv.writer(s);w.writerow('seed round case role sub n ns wall result'.split())
 for seed in (6171,6172):
  rng=random.Random(seed)
  for i in range(12):
   for sub in range(3):
    for k in rng.sample(['zero','global','lua'],3):
     n=600000 if k=='lua' else 100000
     for h in rng.sample(['on','off','aa','c'],4):
      exe=bins['c'] if h=='c' else '/tmp/v61host/iso'
      arg=['-E','-e','package.preload.bench=function() return {} end; assert(loadfile("host.lc"))(arg[1],tonumber(arg[2]))','-'] if h=='c' else []
      t=time.perf_counter_ns()
      v=subprocess.check_output([exe,*arg,k,str(n)],stdin=subprocess.DEVNULL,env={'DIRECT':'1'} if h=='on' else {}).split()
      assert int(v[1])==(0 if k=='zero' else n*(n+1)//2)
      w.writerow([seed,i,k,h,sub,n,float(v[0])*1e9/n,time.perf_counter_ns()-t,int(v[1])])
   s.flush()
