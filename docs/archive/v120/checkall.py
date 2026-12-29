from bench import *
import bench
seen=set()
for name in ['suite','suite17','suite83','field','field17','field83','rev','rev17','rev83','isw','tsw','confirm','holdout','float']:
 for x in csv.DictReader(open(name+'.csv')):
  c=x['case'];n=int(x['reps']);k=c,n,x['warm'],x['checksum']
  if k in seen:continue
  if c=='extra':bench.source=source.replace('local fn=assert(cases[case])','''function cases.extra(seed)
 local v=seed+0.5
 for i=1,8192 do v=v*0.999+0.123*i end
 return math.floor(v*1000)
end
local fn=assert(cases[case])''')
  z,_,_=invoke('C',c,n);assert z==(Decimal(k[2]),Decimal(k[3])),k
  seen.add(k)
print('C matched',len(seen))
