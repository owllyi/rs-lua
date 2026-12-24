import os,random,subprocess,sys,csv
hosts=dict(zip(("C","main","V6","repeat"),sys.argv[1:]+[sys.argv[3]],strict=True))
cases=[(m,1) for m in "inline plain reader closed open".split()]
cases.extend((m,k) for m in "arith load store update orders".split() for k in (1,0,-5))
w=csv.writer(sys.stdout,lineterminator="\n")
w.writerow("cpu round mode offset host result ms".split())
checks={}
for cpu in (2,3):
    os.sched_setaffinity(0,{cpu})
    rng=random.Random(6600+cpu)
    for r in range(10):
        for m,k in rng.sample(cases,len(cases)):
            for h in rng.sample(list(hosts),len(hosts)):
                result,sec=subprocess.check_output([hosts[h],"-E","probe.lua",m,str(k),"400000"],timeout=10,text=True).split()
                group="sum" if m in ("inline","plain","reader","closed","open") else m
                if checks.setdefault(group,result)!=result or float(sec)<=0:
                    raise ValueError((m,k,h,result))
                w.writerow([cpu,r,m,k,h,result,float(sec)*1000])
        sys.stdout.flush()
