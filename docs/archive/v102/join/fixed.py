import os,sys,random,csv,subprocess
sys.path.insert(0,os.environ['R']+'/benchmarks/lua-suite')
import run
src="local case,reps='join',180\n"+run.SOURCE
ref=run.invoke(os.environ['LUA_SRC']+'/lua','join',180)[0]
with open('fixed.csv','x') as f:
 w=csv.writer(f);w.writerow('cpu round seed order host warm checksum ms'.split())
 for cpu in [2,3]:
  os.sched_setaffinity(0,{cpu})
  rng=random.Random(32)
  for i in range(32):
   seed=rng.getrandbits(32)
   order=['main','both','repeat','duplicate'] if i%2==0 else ['both','main','duplicate','repeat']
   for j,h in enumerate(order):
    a,b,t=subprocess.check_output(['./'+('main' if h in ('main','repeat') else 'both'),str(seed)],text=True,input=src).split()
    assert (a,b)==ref and float(t)>0
    w.writerow([cpu,i,seed,j,h,a,b,1000*float(t)])
   f.flush()
