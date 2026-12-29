"""Count VM-observed stdlib calls in one isolated invocation of each suite case, no timing."""
import os,sys,csv,subprocess
from pathlib import Path
a=Path.cwd()
sys.path.insert(0,str(Path(os.environ['R'])/'benchmarks/lua-suite'))
import run
from collections import Counter
entries=run.SOURCE.split('local fn=assert(cases[case])')[0]
probe=r'''
local byfn,counts={},{}
for _,name in ipairs({'_G','package','coroutine','debug','io','os','math','string','table','utf8'}) do
  for k,f in pairs(_G[name]) do if type(f)=="function" then byfn[f]=(name=='_G' and 'base' or name)..'.'..k end end
end
byfn[require]='package.require'
local iter=ipairs({})
byfn[iter]='base.ipairsaux'
local function count()
  local id=byfn[debug.getinfo(2,'f').func]
  if id then counts[id]=(counts[id] or 0)+1 end
end
local fn=assert(cases[case])
debug.sethook(count,'c')
local value=fn(17)
debug.sethook()
counts['debug.sethook']=nil
print(value)
for k,n in pairs(counts) do print(k,n) end
'''
libs={k:next((a/'pack').glob(p)) for k,p in (run.LIBS|run.EXTRA).items()}
import json
suite=json.loads((a/'data/suite/meta.json').read_text())
warms={r['case']:r['warm'] for r in csv.DictReader(open('data/suite/time.csv'))}
with open('data/calls.csv','w') as f:
    w=csv.writer(f);w.writerow(['case','library_function','calls_per_seed17','experimental_route'])
    for case in suite['cases']:
        pre=f"local case='{case}'\n"
        if case in libs: pre+=f'local m=assert(loadfile("{libs[case]}","t"))("{libs[case].stem}")\n'
        r=subprocess.run([os.environ['B'],'-E','-'],input=pre+entries+probe,text=True,capture_output=True,cwd=a/'tmp',timeout=15)
        assert r.returncode==0,(case,r.stderr)
        lines=r.stdout.splitlines();assert lines[0]==warms[case],(case,lines[0],warms[case])
        k=0
        for l in sorted(lines[1:]):
            fun,n=l.split()
            hit=fun in ('base.ipairsaux','base.ipairs','base.type','base.next','base.rawget','base.rawset','base.rawlen','base.rawequal','base.select')
            w.writerow([case,fun,n,int(hit)]);k+=int(n)*int(hit)
        print(case,k,flush=True)
