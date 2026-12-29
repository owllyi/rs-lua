import sys,os,statistics as st
from pathlib import Path
sys.path.insert(0,os.environ['R']+'/benchmarks/lua-suite')
import report
m,d=report.read(Path(sys.argv[1]))
for h in m['hosts']:
 print(h,*[round(st.median(d[b,r,c,h]/d[b,r,c,'base'] for b in bs for r in range(m['rounds'])),4) for c in ('template','middleclass') for bs in [[0],[1],[0,1]]])
