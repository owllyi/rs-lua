from perf import *
import bench
bench.source=source.replace('local fn=assert(cases[case])','''function cases.fp(seed)
 local v=seed+0.5
 for i=1,8192 do v=v*0.999+0.123*i end
 return math.floor(v*1000)
end
function cases.mix(seed)
 local s=0
 for i=1,8192 do local x=i%2==0 and seed or 1.25;s=s+x+x*0.97 end
 return math.floor(s*100)
end
local fn=assert(cases[case])''')
reps.update(fp=55,mix=42)
if __name__=='__main__':
 batch('switch',{str(m)+s:('switch',m) for m in range(3) for s in 'ab'},'ast closure motion middleclass compile orders'.split(),[2,3,3,2],1.2)
 for suffix in ('','17','83'):
  roles={h:(h+suffix,0) for h in ['base','t','guard','a','m','am']}
  roles.update(repeat=('base'+suffix,0),C=('C',0))
  batch('test'+suffix,roles,list(cases)+['fp','mix'],[2,3] if suffix!='17' else [3,2],.65)
