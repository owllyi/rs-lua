"""Replay P1.2 Callgrind event files without adding new VM probes."""
from pathlib import Path
import sys
sys.path.insert(0,str(Path(__file__).resolve().parents[1]/'v7/P1.2'))
from report import totals
from edges import edges
for k in ('E0','E7','field','lua','builtin','ast','motion','pool','behavior','combat'):
    n=10000 if k in ('E0','E7','field','lua','builtin') else 7
    for h in (['C','V6','R'] if n==10000 else ['V6']):
        paths=[Path(sys.argv[1])/f'{k}-{h}-{m}.cg' for m in (n,n*2)]
        a,b=map(totals,paths)
        x,y=map(edges,paths)
        print(k,h,*[round((b[t]-a[t])/n,2) for t in ('Ir','Dr','Dw','Bc','Bi') if t in a],
              *[round(sum(v for key,v in (y-x).items() if name in key)/n,2)
                for name in ('rs_invoke_c','rs_base_type','new_string','write_slot')])

# Inclusive edge totals on synchronous traces. Do not sum nested rows.
import re
from collections import Counter


def inclusive(path):
    rows=path.read_text().splitlines()
    pos=next(len(x.split())-1 for x in rows if x.startswith("positions:"))
    names={}
    for line in rows:
        m=re.match(r'c?fn=(\(\d+\)) (.+)',line)
        if m: names[m[1]]=m[2]
    result=Counter()
    for i,line in enumerate(rows):
        if line.startswith('cfn='):
            assert rows[i+1].startswith('calls=')
            result[names.get(line.split()[0][4:],'unknown')]+=int(rows[i+2].split()[pos])
    return result


for k,n in [('builtin',10000),('ast',7),('combat',7)]:
    paths=[Path(sys.argv[1])/f'{k}-V6-{m}.cg' for m in (n,2*n)]
    a,b=map(inclusive,paths)
    x,y=map(edges,paths)
    key="rs_invoke_c'2"
    calls=y[key]-x[key]
    wrapped=sum((b[name]-a[name]) for name in a.keys()|b.keys() if name.startswith("rs_wrap_"))
    print("per protected call",k,"guard",(b[key]-a[key]-wrapped)/calls,"wrapper",wrapped/calls)
    for name,v in (b-a).items():
        if any(s in name for s in ('new_string::<true>', 'lbaselib::evaluate','rs_base_type','rs_wrap_base_type')):
            print(k,name,v/calls)

for case,n in [('builtin',10000),('ast',7)]:
    a,b=[edges(Path(sys.argv[1])/f'{case}-C-{i}.cg') for i in (n,2*n)]
    print(case,'C, per unit',[(key,(b[key]-a[key])/n)
          for key in ('lua_pushstring','luaS_new','luaS_newlstr')])
