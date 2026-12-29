import os,subprocess,collections,csv
from pathlib import Path
a=Path.cwd()
with open('data/diff.csv','w') as out:
    w=csv.writer(out); w.writerow(['group','index','role','C','actual'])
    count=0
    for name,exe in [('C',os.environ['C']),('main',os.environ['B']),('switch',a/'bin/lua-switch'),('static',a/'bin/lua-static')]:
        p=subprocess.run([exe,'-E','fixtures/diff.lua'],capture_output=True,timeout=45)
        assert p.returncode==0 and not p.stderr,(name,p.stderr,p.stdout[-400:])
        (a/'data'/('diff-'+name+'.tsv')).write_bytes(p.stdout)
        rows=p.stdout.decode().splitlines()
        if name=='C':ref=rows
        assert len(rows)==len(ref)
        diffs=collections.Counter()
        for r,s in zip(ref,rows,strict=True):
            if r!=s:
                group,i,result=r.split('\t',2)
                assert (group,i)==tuple(s.split('\t',2)[:2])
                diffs[group]+=1
                w.writerow([group,i,name,result,s.split('\t',2)[2]])
                count+=1
        print(name,len(rows),dict(diffs))
print('differing lines',count)
