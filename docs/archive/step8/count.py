from test import *
with open('counts.csv','x') as f:
 w=csv.writer(f);w.writerow(['case','mode','dispatch','Q','ip_hits','field_hits']+list(range(128)))
 for c in cases:
  for h,m in roles.items():
   if h not in ['on','noQ','noI','both']:continue
   setup(h,m)
   def count(n):
    init=f"local case,reps='{c}',{n}\n"
    if c in libs:init+=f'local m=assert(loadfile("{libs[c]}","t"))("{libs[c].stem}")\n'
    Path('sample.lua').write_text(init+source)
    p=subprocess.run(['bin/profile','sample.lua'],input='1\n1\n',text=True,capture_output=True,check=True)
    return json.loads(p.stderr),p.stdout
   a,x=count(7);b,_=count(0)
   if h=='on':ref=x
   assert x==ref
   d=[i-j for i,j in zip(a,b)]
   assert h not in ['noQ','both'] or sum(d[86:128])==0
   assert h not in ['noI','both'] or d[128]==0
   w.writerow([c,h,sum(d[:128]),sum(d[86:128]),*d[128:],*d[:128]])
