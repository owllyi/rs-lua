import subprocess,csv,collections
s=open('cases.lua').read().split('local warm=')[0]
with open('nodes.csv','w') as f:
 w=csv.writer(f);w.writerow('case trial writes liveInt cached sameTableUnknownDepth probes'.replace('sameTableUnknownDepth','cachedLong').split())
 for c in 'combat pool objects churn orders config'.split():
  for j in range(8):
   p=subprocess.run(['bin/diag','-E','-'],input=f"local case='{c}'\n"+s+'for i=1,7 do fn(17+i%7) end',text=True,capture_output=True,check=True)
   cache={};n=live=hit=long=probes=0
   for line in p.stderr.splitlines():
    tag,pc,pos,d,num=line.split();assert tag=='S';n+=1
    if num=='1':
     live+=1;probes+=int(d)
     if cache.get(pc)==pos:hit+=1;long+=int(d)>1
     cache[pc]=pos
   w.writerow([c,j,n,live,hit,long,probes])
