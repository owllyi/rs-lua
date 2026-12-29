from bench import *
from collections import Counter
with open('counts.csv','w') as f:
 w=csv.writer(f);w.writerow('case trial i t f lua newCI exact1'.split())
 for c in cases:
  for j in range(3):
   def runone(n):
    init=f"local case,reps='{c}',{n}\n"
    if c in libs:init+=f'local m=assert(loadfile("{libs[c]}","t"))("{libs[c].stem}")\n'
    p=subprocess.run(['bin/hits','-E','-'],text=True,input=init+source.split('print("ready"')[0]+'local s=0;for i=1,reps do s=s+fn(17+i%7) end print(s)',capture_output=True,check=True)
    return Counter(p.stderr.splitlines())
   a=runone(7);a.subtract(runone(0));w.writerow([c,j,a['i'],a['t'],a['f'],sum(v for k,v in a.items() if k.startswith('l ')),sum(v for k,v in a.items() if k.startswith('l 1 ')),a['l 0 1 1']])
