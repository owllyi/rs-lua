"""Differential Cachegrind Ir for real VM runs. Pass executables as arguments."""
from pathlib import Path
import subprocess
import sys
import tempfile

src = (Path(__file__).resolve().parents[2]/'benchmarks/lua-suite/cases.lua').read_text()
with tempfile.TemporaryDirectory() as d:
    path = Path(d)/'counts'
    for name in ('behavior','closure','combat','motion','join'):
        checks = {}
        totals = []
        for host in sys.argv[1:]:
            counts = []
            for n in (1,5):
                script = f"local case,reps='{name}',{n}\n"+src
                res = subprocess.run(['valgrind','-q','--tool=cachegrind',
                    '--cachegrind-out-file='+str(path),host,'-E','-'],
                    text=True,capture_output=True,input=script,check=True,timeout=60)
                check = res.stdout.split()[:2]
                if len(check)!=2 or checks.setdefault(n,check)!=check:
                    raise ValueError((name,host,check))
                counts.append(int(path.read_text().split('summary:')[-1]))
            totals.append((counts[1]-counts[0])/4)
        print(name,*totals,flush=True)
