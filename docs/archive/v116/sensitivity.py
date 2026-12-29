import os,sys,statistics as st,math
from pathlib import Path
sys.path.insert(0,os.environ['S'])
from report import read
m,d=read(Path('data/suite'))
core=[c for c,v in m['cases'].items() if v not in ['libraries','stress']]
for h in ['field','call','repeat']:
 for ref in ['base','repeat','both']:
  def v(c,b,r):
   a,x,y=[math.log(d[b,r,c,t]) for t in ['base','repeat',h]]
   return y-{'base':a,'repeat':x,'both':(a+x)/2}[ref]
  vals=[[v(c,b,r) for b in range(2) for r in range(12)] for c in core]
  print(h,ref,*[round(100*math.expm1(st.mean(map(fn,vals))),2) for fn in (st.median,st.mean)])
