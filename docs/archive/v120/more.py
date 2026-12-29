from perf import *
import bench
for suffix in ('','17','83'):
 roles={h+s:(h+suffix,0) for h in ['base','f'] for s in 'ab'}
 batch('field'+suffix,roles,cases,[2,3],.7)
bench.source=source.replace('local fn=assert(cases[case])','''function cases.extra(seed)
 local v=seed+0.5
 for i=1,8192 do v=v*0.999+0.123*i end
 return math.floor(v*1000)
end
local fn=assert(cases[case])''')
reps['extra']=55
batch('float',{str(m)+s:('float',m) for m in range(4) for s in 'ab'},['motion','extra'],[2,3,3,2],1.1)
