import os,time,subprocess,sys,csv,random,json,statistics,math,signal
from pathlib import Path
import run
from decimal import Decimal
os.environ['OMNILUA_VERSION']='5.5'
pack=Path(os.environ['A'])/'pack'
libs={k:next(pack.glob(v)).resolve() for k,v in (run.LIBS|run.EXTRA).items()}
groups=run.GROUPS|dict(libraries=' '.join(libs),stress='small hot wide skew')
cases={k:g for g,v in groups.items() for k in v.split()}
source=run.SOURCE.split('local start=os.clock()')[0]+"""
print("ready", _VERSION)
io.flush()
assert(io.read("l"))
local checksum=0
for i=1,reps do checksum=checksum+fn(17+i%7) end
print("done",warm,checksum)
io.flush()
assert(io.read("l"))
"""
def timeout(*args):raise TimeoutError()
signal.signal(signal.SIGALRM,timeout)
def invoke(h,c,n):
 init=f"local case,reps='{c}',{n}\n"
 if c in libs:init+=f'local m=assert(loadfile("{libs[c]}","t"))("{libs[c].stem}")\n'
 path=Path('sample.lua')
 path.write_text(init+source)
 with subprocess.Popen(['bin/'+h,str(path)],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE) as p:
  signal.alarm(15)
  try:
   ready=p.stdout.readline().split()
   if ready!=[b'ready',b'Lua',b'5.5']:raise ValueError(ready)
   clock=((~p.pid)<<3)|2  # Linux process CPU clock
   t=time.clock_gettime_ns(clock)
   wall=time.perf_counter_ns()
   p.stdin.write(b'1\n');p.stdin.flush()
   result=p.stdout.readline()
   elapsed=time.perf_counter_ns()-wall
   cpu=time.clock_gettime_ns(clock)-t
   extra,err=p.communicate(b'1\n',timeout=5)
   if p.returncode or extra or err:raise ValueError((p.returncode,extra,err[:300]))
   done,w,x=result.split()
   assert done==b'done' and cpu>0
   return (Decimal(w.decode()),Decimal(x.decode())),cpu/1e6,elapsed/1e6
  except Exception as e:
   if p.poll() is None:p.kill()
   if not p.stderr.closed:print(h,c,e,p.stderr.read()[:350],flush=True)
   raise
  finally:signal.alarm(0)
if __name__=='__main__':
 for c in cases:
  ref=None
  for h in ['C','rs','rust','omni']:
   try:
    check,_,_=invoke(h,c,7)
    if ref is None:ref=check
    assert ref==check,(ref,check)
   except Exception as e:print('FAIL',c,h,repr(e),flush=True)
