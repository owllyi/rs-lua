import csv,sys,tempfile,pathlib,subprocess,random
src=pathlib.Path(sys.argv[1]).read_text()
hosts=dict(zip(['C','V6','typed'],sys.argv[2:],strict=True))
rng=random.Random(620)
with tempfile.TemporaryDirectory() as d,open('shift.csv','w') as f:
    w=csv.writer(f,lineterminator='\n')
    w.writerow(['round','shift','host','metric','per_rep'])
    p=pathlib.Path(d)/'cg'
    checks={}
    for r in range(-1,13):
        for shift,h in rng.sample([(i,h) for i in (0,1) for h in hosts],6):
            body=src.replace('local k=(i*seed)%keys',f'local k=(i*seed)%keys+{shift}')
            vals=[]
            for n in ((1,5) if r<0 else (40,)):
                cmd=[hosts[h],'-E','-']
                if r<0: cmd=['valgrind','-q','--tool=callgrind','--callgrind-out-file='+str(p)]+cmd
                out=subprocess.check_output(cmd,input=f"local case,reps='hot',{n}\n"+body,text=True).split()
                assert checks.setdefault(n,out[:2])==out[:2]
                if r<0: vals.append(int(p.read_text().split('summary: ')[1].split()[0]))
            w.writerow([r,shift,h,'Ir' if r<0 else 'us',(vals[1]-vals[0])/4 if r<0 else float(out[2])*1e6/n])
            f.flush()
