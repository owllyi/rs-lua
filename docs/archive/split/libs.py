import os,sys
from pathlib import Path
sys.path.insert(0,os.environ['R']+'/benchmarks/lua-suite')
import run
run.GROUPS={'network':'packet','config':'parseini'}
roles='base repeat ITD final'.split()
sys.argv=['run.py','data/libs',*[h+'='+str(Path('bin')/('base' if h=='repeat' else h)) for h in roles],'--pack',os.environ['A']+'/pack','--extra','--cpus','2,3','--rounds','12','--ms','28']
run.main()
