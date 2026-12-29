import sys,os
from pathlib import Path
sys.path.insert(0,'benchmarks/lua-suite')
import run
run.GROUPS={'text':'template','game':'combat','ai':'path','async_jobs':'events','stress':'small'}
run.LIBS={'middleclass':run.EXTRA['middleclass']}
sys.argv=['run.py',os.environ['D']+'/data/recheck','base='+os.environ['B'],'repeat='+os.environ['B'],'opt='+str(Path('target/release/lua').resolve()),'--pack',os.environ['A']+'/pack','--cpus','2,3','--rounds','15','--ms','45']
run.main()
