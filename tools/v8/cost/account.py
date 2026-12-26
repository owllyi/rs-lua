"""Separate exclusive function costs from marginal opcode estimates."""
import csv,re,sys
from collections import Counter
from pathlib import Path
p,root=map(Path,sys.argv[1:])

def costs(path):
    names={}
    counts=Counter()
    skip=False
    for line in path.read_text().splitlines():
        match=re.match(r'c?fn=\((\d+)\) (.*)',line)
        if match:names[match[1]]=match[2]
        if line.startswith('fn='):fn=line.split('(')[1].split(')')[0]
        if line.startswith('calls='):skip=True
        if re.match(r'^(0x|[+*-])',line):
            if not skip:counts[fn]+=int(line.split()[2])
            skip=False
        if line.startswith('totals:'):total=int(line.split()[1])
    if abs(sum(counts.values())-total)>100:raise ValueError(path)
    result=Counter()
    for idx,v in counts.items():result[names[idx]]+=v
    return result

def explain(k,h,files):
    a,b=map(costs,files)
    b.subtract(a)
    print(k,h,round(sum(b.values())/1e4,2),[(n,round(v/1e4,2)) for n,v in b.most_common() if v>=5000])

for k in ['E0','E7','field','array','lua','builtin']:
    for h in ['C','V6','R']:
        explain(k,h,[p/f'{k}-{h}-{n}.cg' for n in (10000,20000)])
explain('builtin','cache',[root/f'cache-{n}.cg' for n in (10000,20000)])
with (root/'probe.csv').open() as f:
    d={(r['host'],r['case'],int(r['size'])):int(r['Ir']) for r in csv.DictReader(f)}
for h,loop in zip('CVR',[29,57,42]):
    vals=[((d[h,k,20000]-d[h,k,10000])/1e4-loop)/8 for k in 'ADDI MODK MULK ADD GETFIELD SETFIELD'.split()]
    print(h,*[round(x,2) for x in vals],'E7',loop+sum(vals[:4])+sum(vals[2:4]),'field',loop+vals[0]+sum(vals[4:]))
    for k in ['loops','nbody','fib']:print(k,d[h,k,2]-d[h,k,1])
