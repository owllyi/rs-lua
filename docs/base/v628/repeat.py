import csv,sys,subprocess,random,statistics,os,pathlib
hosts=dict(zip(('C','V6','reuse'),sys.argv[2:],strict=True))
src=pathlib.Path(sys.argv[1]).read_text()
rng=random.Random(628)
with open('repeat.csv','w') as f:
    w=csv.writer(f,lineterminator='\n')
    w.writerow(['case','cpu','round','host','seconds'])
    for case in ['pool','scheduler','records','wide','matrix','orders']:
        def run(h,n):
            a,b,t=subprocess.check_output([hosts[h],'-E','-'],input=f"local case,reps='{case}',{n}\n"+src,text=True).split()
            return (a,b),float(t)
        n=max(1,round(.15/run('V6',10)[1]))
        ref=run('C',n)[0]
        ratios=[]
        for cpu in (2,3):
            os.sched_setaffinity(0,{cpu})
            for r in range(10):
                times={}
                for h in rng.sample(list(hosts),3):
                    out,t=run(h,n)
                    assert out==ref
                    times[h]=t
                    w.writerow([case,cpu,r,h,t])
                ratios.append(times['reuse']/times['V6'])
        print(case,n,*[round(statistics.median(a),4) for a in [ratios[:10],ratios[10:],ratios]],sum(x<1 for x in ratios))
