import os,sys,subprocess
from pathlib import Path
a=Path.cwd()
sys.path.insert(0,str(Path(os.environ['R'])/'benchmarks/lua-suite'))
import run
# Only labels and group membership are restricted. No changes to case code or protocol.
run.GROUPS={'game':'combat spatial','ai':'path behavior','language':'ast compile','network':'packet','memory':'churn','text':'template','numeric':'motion','async_jobs':'events'}
run.LIBS={'semver':run.EXTRA['semver'],'base64':run.LIBS['base64']}
sys.argv=['run.py','data/recheck',f"C={os.environ['C']}",f"main={os.environ['B']}",f"repeat={os.environ['B']}",f"off={a}/bin/lua-off",f"on={a}/bin/lua-all",f"static={a}/bin/lua-static",'--cpus','2,3','--rounds','20','--ms','50','--pack',f'{a}/pack']
run.main()
