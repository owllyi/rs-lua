import os,sys,random,csv,subprocess,pathlib
suite,c,v,o,d=sys.argv[1:]
hosts={"C":c,"V":v,"O":o,"D":d}
src=pathlib.Path(suite).read_text()
rng=random.Random(625)
with open('forced.csv','w') as f:
    w=csv.writer(f,lineterminator='\n')
    w.writerow(['cpu','round','case','host','ms'])
    ref=None
    for cpu in (2,3):
        os.sched_setaffinity(0,{cpu})
        for r in range(20):
            for case in rng.sample(['orig','split','chain'],3):
                code=src
                if case!='orig':
                    code=code.replace('r.id','r.a').replace('r.v','r.b' if case=='split' else 'r.c')
                for h in rng.sample(list(hosts),len(hosts)):
                    out=subprocess.check_output([hosts[h],'-E','-'],input="local case,reps='pool',60\n"+code,text=True).split()
                    if ref is None: ref=out[:2]
                    assert ref==out[:2] and float(out[2])>0
                    w.writerow([cpu,r,case,h,float(out[2])*1000])
            f.flush()
