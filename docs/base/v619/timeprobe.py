import csv,random,subprocess,sys,statistics
hosts=dict(zip(['C','V6','direct'],sys.argv[1:],strict=True))
cases=dict(array='t[1]=i',field='t.a=i',read='x=t[1]',lookup='x=t.a',dynamic='t[k]=i',mix='t[1]=i x=t[1]+t.a t.a=x')
rng=random.Random(619)
with open('ns.csv','w') as f:
    w=csv.writer(f,lineterminator='\n')
    w.writerow(['case','host','round','ns'])
    for key,stmt in cases.items():
        samples={h:[] for h in hosts}
        for r in range(13):
            for h in rng.sample(list(hosts),3):
                code=f"""local t,k,x={{1,a=1}},1,0
local s=os.clock()
for i=1,200000 do {' '.join([stmt]*8)} end
print(t[1],t.a,x,os.clock()-s)"""
                out=subprocess.check_output([hosts[h],'-E','-'],input=code,text=True).split()
                if not r and not any(samples.values()): ref=out[:-1]
                assert ref==out[:-1]
                ns=float(out[-1])*625
                samples[h].append(ns)
                w.writerow([key,h,r,ns])
        print(key,*[round(statistics.median(v),3) for v in samples.values()])
