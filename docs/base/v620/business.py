import csv, pathlib, subprocess, sys, tempfile
src=pathlib.Path(sys.argv[1]).read_text()
hosts=dict(zip(['C','V6','typed'],sys.argv[2:],strict=True))
w=csv.writer(sys.stdout,lineterminator='\n')
w.writerow(['case','sample','host','ir1','ir5','per_rep'])
with tempfile.TemporaryDirectory() as d:
    p=pathlib.Path(d)/'out'
    expected={}
    for case in ['combat','orders','hot','behavior']:
        for sample in range(3):
            for label,host in hosts.items():
                counts=[]
                for n in (1,5):
                    out=subprocess.check_output(['valgrind','--tool=callgrind','-q','--callgrind-out-file='+str(p),host,'-E','-'],input=f"local case,reps='{case}',{n}\n"+src,text=True)
                    check=out.split()[:2]
                    assert expected.setdefault((case,n),check)==check
                    counts.append(int(p.read_text().split('summary: ')[1].split()[0]))
                w.writerow([case,sample,label,*counts,(counts[1]-counts[0])/4])
                sys.stdout.flush()
