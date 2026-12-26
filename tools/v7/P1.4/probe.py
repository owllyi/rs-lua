"""Use P1.2 fixtures and the frozen suite. Run outside the timing harness."""
import json
from pathlib import Path
import subprocess as sp
import sys

here = Path(__file__).resolve().parent
sys.path.insert(0, str(here.parent/'P1.2'))
from report import totals

root, c, fixtures = map(Path, sys.argv[1:])
source = (here.parents[2]/'benchmarks/lua-suite/cases.lua').read_text()
checks = {}


def run(name, args, script=None):
    p = sp.run(args, input=script, capture_output=True, text=True, check=True, timeout=120)
    result = p.stdout.split()
    if name[0] in ('pool','churn','ring'):
        result.pop()
    if not result or checks.setdefault(name, result) != result:
        raise ValueError((name, result))
    return p


for host in ('C','original','compact'):
    exe = c if host == 'C' else root/(host+'-count-0')
    for live in (64,4096):
        for policy in ('fresh','reuse'):
            p = run(('ring',live),[exe,here/'ring.lua',str(live),'65536',policy])
            rows = [(int(x.split()[1]),json.loads(x.split(' ',2)[2]))
                    for x in p.stderr.splitlines() if x.startswith('snapshot ')]
            if host != 'C':
                (start,_),(_,work),(end,gc) = rows
                work[1] -= start
                if work[2]-work[3]-gc[3] != live or end-start != 96*live:
                    raise ValueError(rows)
                print(host,live,policy,*work,'final',gc[3],end-start,flush=True)
    for case in ('array','field','new','E7','pool','churn'):
        business = case in ('pool','churn')
        step = 7 if business else 10000
        if host != 'C':
            if business:
                script = f"local case,reps='{case}',7\n"+source.replace(
                    'local start=os.clock()', "collectgarbage('count')\nlocal start=os.clock()").replace(
                    'local elapsed=os.clock()-start',"local elapsed=os.clock()-start\ncollectgarbage('count')")
            else:
                script = "arg[1]='10000'\n"+(fixtures/(case+'.lua')).read_text().replace(
                    'for i=1,n', "collectgarbage('count')\nfor i=1,n",1)+"\ncollectgarbage('count')"
            p = run((case,step),[exe,'-E','-'],script)
            rows = [x for x in p.stderr.splitlines() if x.startswith('snapshot ')]
            if len(rows)!=2:
                raise ValueError(rows)
            print(host,case,*rows,flush=True)
        data = []
        for n in (step,2*step):
            path = root/f'{case}-{host}-{n}.cg'
            binpath = c if host == 'C' else root/(host+'-0')
            args = ['valgrind','--quiet','--tool=callgrind','--cache-sim=yes','--branch-sim=yes',
                    '--callgrind-out-file='+str(path),binpath]
            if business:
                run((case,n),args+['-E','-'],f"local case,reps='{case}',{n}\n"+source)
            else:
                run((case,n),args+[fixtures/(case+'.bin'),str(n)])
            data.append(totals(path))
        print(case,host,*[round((data[1][k]-data[0][k])/step,3)
                          for k in ('Ir','Dr','Dw','D1mr','D1mw')],flush=True)
