import os,sys
from pathlib import Path
sys.path.insert(0,os.environ['R']+'/benchmarks/lua-suite')
import run
run.GROUPS={'text':'logs template','config':'parseini config','numeric':'motion','network':'routing'}
sys.argv=['run.py','data/isolate',*[h+'='+str((Path('bin')/('off' if h=='repeat' else h)).resolve()) for h in ['off','repeat','hot','on']],'--rounds','12','--ms','26','--cpus','2,3']
run.main()
