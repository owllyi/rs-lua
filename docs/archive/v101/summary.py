import sys,os,csv
from pathlib import Path
sys.path.insert(0,os.environ['R']+'/benchmarks/lua-suite')
import report
for sub in ['full','isolate','recheck','confirm']:
 m,d=report.read(Path('data')/sub);print(sub,len(d))
for k,n in [('data/micro/time.csv',2240),('data/focused.csv',864)]:
 a=list(csv.DictReader(open(k)));assert len(a)==n
 print(k,len(a))
