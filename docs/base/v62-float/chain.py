import os,sys,csv,random,subprocess,itertools
w=csv.writer(sys.stdout,lineterminator="\n")
w.writerow("cpu round kind lanes ns".split())
for cpu in (2,3):
    os.sched_setaffinity(0,{cpu})
    r=random.Random(7250+cpu)
    for n in range(12):
        runs=list(itertools.product(range(4),(0,3)))
        r.shuffle(runs)
        for k,m in runs:
            value=float(subprocess.check_output([sys.argv[1],str(k),str(m)],timeout=5))
            w.writerow([cpu,n,["gpr","xmm","regin","regboth"][k],m+1,value])
