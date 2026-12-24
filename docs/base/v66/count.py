import subprocess,re,sys,csv
w=csv.writer(sys.stdout,lineterminator="\n")
w.writerow("mode offset host n ir".split())
cases=[(m,1) for m in "inline plain reader closed open".split()]
cases.extend((m,k) for m in "arith load store update orders".split() for k in (1,0,-5))
for m,k in cases:
    for h,b in zip(("C","main","V6"),sys.argv[1:],strict=True):
        for n in (5000,25000):
            p=subprocess.run(["valgrind","--tool=callgrind","--callgrind-out-file=/dev/null",
                b,"-E","probe.lua",m,str(k),str(n)],capture_output=True,text=True,check=True)
            w.writerow([m,k,h,n,re.search(r"Collected :\s+(\d+)",p.stderr)[1]])
        sys.stdout.flush()
