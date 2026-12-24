"""Matched update-heavy and miss-heavy controls, without Callgrind."""
import random,subprocess,csv,sys
hosts=dict(zip(['C','before','write','fields'],sys.argv[1:],strict=True))
tests={'update':'local t={e=2} for i=1,300000 do t.e=i end s=t.e',
       'insert':'for i=1,25000 do local t={} t.e=i s=s+t.e end',
       'array':'local t={2} for i=1,300000 do t[1]=i end s=t[1]',
       'read':'local t={e=2} for i=1,300000 do s=s+t.e end',
       'arithmetic':'for i=1,300000 do s=s+i end'}
tests['matrix']='for rep=1,32 do for i=1,16 do for j=1,16 do local v=0 for k=1,16 do v=v+m[i][k]*m[k][j] end s=s+v*(i+j) end end end'
from pathlib import Path
import tempfile
with tempfile.TemporaryDirectory() as tmp,open('counts.csv','w') as out:
    w=csv.writer(out,lineterminator='\n')
    w.writerow(['case','host','instructions','reads','writes','conditional','indirect'])
    path=Path(tmp)/'out'
    for k,body in tests.items():
        pre='local m={} for i=1,16 do m[i]={} for j=1,16 do m[i][j]=(i*j+17)%17 end end ' if k=='matrix' else ''
        for h,exe in hosts.items():
            rows=[]
            for n in (0,1):
                code=pre+f'local s=0 for rep=1,{n} do '+body+' end print(s)'
                result=subprocess.check_output(['valgrind','-q','--tool=callgrind','--cache-sim=yes',
                    '--branch-sim=yes','--callgrind-out-file='+str(path),exe,'-E','-'],input=code,text=True)
                if n:
                    assert result.strip()==next(x['checksum'] for x in csv.DictReader(open('micro.csv')) if x['case']==k)
                lines=path.read_text().splitlines()
                def get(t):return next(x.split()[1:] for x in lines if x.startswith(t+':'))
                rows.append(dict(zip(get('events'),map(int,get('summary')))))
            w.writerow([k,h,*[rows[1][a]-rows[0][a] for a in ['Ir','Dr','Dw','Bc','Bi']]])
            out.flush()
