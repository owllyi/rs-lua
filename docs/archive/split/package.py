import csv,os,sys,zipfile,hashlib
from pathlib import Path as P
sys.path.insert(0,os.environ['R']+'/benchmarks/lua-suite')
import report
for name in ['full','focus','split','middle','libs']:
 m,d=report.read(P('data')/name)
 print(name,len(d))
assert all(r['exit']=='0' and r['equal_to_C']=='True' for r in csv.DictReader(open('hosttest/data/hosts.csv')))
paths=[p for p in P('data').rglob('*') if p.suffix in ('.csv','.sha256','.json')]
paths.extend(p for p in P('.').glob('*') if p.is_file() and p.suffix in ('.patch','.log','.sh','.py','.lua','.md'))
paths.extend([P('hosttest/data/hosts.csv'),P('hosttest/hosts.log')])
files={str(p):p.read_bytes() for p in paths}
for s in ['optimized/stdlib.patch','optimized/hosts.py','optimized/micro.py','optimized/random.lua','stdlib-audit/tools/workloads.py','stdlib-audit/tools/micro_report.py','stdlib-audit/pack/SHA256SUMS']:
 files['inputs/'+s]=(P('..')/s).read_bytes()
files['LICENSE-rs-lua.txt']=(P(os.environ['R'])/'LICENSE').read_bytes()
files['SHA256SUMS']=''.join(hashlib.sha256(v).hexdigest()+'  '+k+'\n' for k,v in files.items()).encode()
with zipfile.ZipFile('stdlib-validation.zip','w',zipfile.ZIP_DEFLATED) as z:
 for k,v in files.items():z.writestr(k,v)
with zipfile.ZipFile('stdlib-validation.zip') as z:assert z.testzip() is None
print(len(files))
