import sys,os
from pathlib import Path
sys.path.insert(0,os.environ['R']+'/benchmarks/lua-suite')
import run
run.GROUPS={'game':'combat spatial','numeric':'motion','text':'template logs','config':'parseini config','objects':'objects','ai':'path'}
sys.argv=['run.py','data/recheck','main='+os.environ['B'],'repeat='+os.environ['B'],'combo='+str(Path('bin/combo').resolve()),'--rounds','16','--ms','36','--cpus','2,3']
run.main()
