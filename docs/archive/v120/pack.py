import zipfile,pathlib
from pathlib import Path
with zipfile.ZipFile('V12.zip','w',8) as z:
 for p in Path('.').iterdir():
  if p.suffix in ['.csv','.patch','.md','.lua','.txt','.json'] and p.name!='sample.lua' or p.name in 'validate.py stats.py robustness.py report.py run.py bench.py perf.py revision.py confirm.py holdout.py nodes.py count.py checkall.py more.py cc layout gate.sh SHA256SUMS gate.log'.split():z.write(p)
with zipfile.ZipFile('V12.zip') as z:assert z.testzip()==None
