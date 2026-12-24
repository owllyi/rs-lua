import sys,csv,random,subprocess,statistics
hosts=dict(zip(['C','V6','select','reuse'],sys.argv[1:],strict=True))
rng=random.Random(628)
with open('fields.csv','w') as f:
    w=csv.writer(f,lineterminator='\n')
    w.writerow(['case','host','round','ns'])
    for k,init,stmt in [('insert','','t[keys[i]]=i'),('hit','for i=1,n do t[keys[i]]=1 end','t[keys[i]]=i')]:
        samples={h:[] for h in hosts}
        for r in range(15):
            for h in rng.sample(list(hosts),len(hosts)):
                code=f"""local n=50000
local keys=table.create(n)
for i=1,n do keys[i]='k'..i end
local t=table.create(0,65536)
{init}
collectgarbage('stop')
local st=os.clock()
for i=1,n do {stmt} end
local dt=os.clock()-st
for i=1,n do assert(t[keys[i]]==i) end
print(dt)"""
                ns=float(subprocess.check_output([hosts[h],'-E','-'],input=code,text=True))*20000
                w.writerow([k,h,r,ns])
                samples[h].append(ns)
        print(k,*[round(statistics.median(x),3) for x in samples.values()])
