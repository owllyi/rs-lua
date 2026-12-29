import os,sys
from pathlib import Path
sys.path.insert(0,os.environ['R']+'/benchmarks/lua-suite')
import run
run.GROUPS={'text':'template'}
run.LIBS={'middleclass':run.EXTRA['middleclass']}
roles=sys.argv[1:] or 'base repeat I T D IT ID TD ITD ITDY G ITDG ITDYG'.split()
sys.argv=['run.py','data/focus',*[h+'='+str(Path('bin')/('base' if h=='repeat' else h)) for h in roles],'--pack',os.environ['A']+'/pack','--cpus','2,3','--rounds','20','--ms','35']
run.main()
