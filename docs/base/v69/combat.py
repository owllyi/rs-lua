import os,sys,subprocess,tempfile,re
from pathlib import Path
c,probe,suite=sys.argv[1:]
src=Path(suite).read_text()
with tempfile.TemporaryDirectory() as tmp:
    p=Path(tmp)/'cg'
    for h in ['C','guard','direct']:
        counts=[]
        for n in (1,11):
            subprocess.run(['valgrind','-q','--tool=callgrind','--callgrind-out-file='+str(p),
                            c if h=='C' else probe,'-E','-'],input=f"local case,reps='combat',{n}\n"+src,
                           text=True,env=dict(os.environ,PROBE_DIRECT=str(int(h=='direct'))),
                           check=True,stdout=subprocess.DEVNULL)
            counts.append(int(p.read_text().split('summary: ')[1].split()[0]))
        print(h,(counts[1]-counts[0])/10)
        out=subprocess.check_output(['callgrind_annotate','--auto=no',str(p)],text=True)
        for row in [s for s in out.splitlines() if re.match(r'^\s*[\d,]+\s+\(',s) and 'PROGRAM TOTALS' not in s][:14]:
            print(row.split(' [')[0].strip())
