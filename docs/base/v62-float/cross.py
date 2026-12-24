import csv,itertools,os,random,subprocess,sys
w=csv.writer(sys.stdout,lineterminator="\n")
w.writerow("cpu round slot lanes kind ns".split())
for cpu in (2,3):
    os.sched_setaffinity(0,{cpu})
    rng=random.Random(8200+cpu)
    for n in range(12):
        runs=list(itertools.product((0,1),(0,3),(0,1)))
        rng.shuffle(runs)
        for slot,mask,k in runs:
            val=float(subprocess.check_output([sys.argv[1+(slot^k)],str(k),str(mask)],timeout=5))
            w.writerow([cpu,n,slot,mask+1,("gpr","xmm")[k],val])
