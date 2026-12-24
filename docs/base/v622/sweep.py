import csv,subprocess,sys,random
hosts=dict(zip(('C','V6','reverse'),sys.argv[1:],strict=True))
rng=random.Random(622)
with open('sweep.csv','w') as f:
    w=csv.writer(f,lineterminator='\n')
    w.writerow(['round','size','op','host','ns'])
    for r in range(11):
        for size in rng.sample([16,1024,65536],3):
            for op in ('read','write'):
                stmt='sum=sum+t[i]' if op=='read' else 't[i]=j'
                src=f"""local n={size}
local t=table.create(n)
for i=1,n do t[i]=i end
local sum=0
local rounds=1048576//n
local start=os.clock()
for j=1,rounds do for i=1,n do {stmt} end end
local dt=os.clock()-start
assert(sum=={1048576*(size+1)//2 if op=='read' else 0})
for i=1,n do assert(t[i]=={'i' if op=='read' else 'rounds'}) end
print(dt)"""
                for h in rng.sample(list(hosts),3):
                    t=float(subprocess.check_output([hosts[h],'-E','-'],input=src,text=True))
                    w.writerow([r,size,op,h,t*1e9/1048576])
