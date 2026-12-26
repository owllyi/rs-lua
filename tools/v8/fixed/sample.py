"""Interleave the default pair with both relative layouts."""
import csv,os,random,sys
from pathlib import Path
sys.path.insert(0,str(Path(__file__).resolve().parents[3]/'benchmarks/lua-suite'))
from run import invoke

root = Path(os.environ['D'])
hosts = {h+'-'+s:root/(h+'-'+s) for h in ('base','cache') for s in ('default','rel16','rel48')}
hosts.update(C=Path(os.environ['C']),repeat=hosts['base-default'])
checks = {}
out = csv.writer(sys.stdout)
out.writerow(['cpu','round','host','case','ms','checksum'])
for cpu in (2,3):
    os.sched_setaffinity(0,{cpu})
    rng = random.Random(8410+cpu)
    for i in range(20):
        for case,n in rng.sample([('matrix',600),('motion',290),('ast',1469)],3):
            for h in rng.sample(list(hosts),len(hosts)):
                result,ms,err = invoke(hosts[h],case,n)
                if err or ms<=0 or checks.setdefault(case,result)!=result:
                    raise ValueError((case,h))
                out.writerow([cpu,i,h,case,ms,result])
            sys.stdout.flush()
