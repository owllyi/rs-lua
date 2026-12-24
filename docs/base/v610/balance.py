"""Rotate the three record keys without changing the comparison or iteration."""
import csv,sys,subprocess,tempfile
from pathlib import Path
suite=Path(sys.argv[4]).read_text().split('function cases.spatial')[0]
with tempfile.TemporaryDirectory() as tmp,open('balance.csv','w') as out:
    p=Path(tmp)/'out'
    w=csv.writer(out,lineterminator='\n')
    w.writerow(['case','host','instructions','checksum'])
    checks={}
    for name in ('array','rotate','original'):
        pieces=[]
        for i in range(32):
            s=suite
            for j,key in enumerate(('energy','hp','armor'),1):
                if name=='array':
                    s=s.replace('.'+key,f'[{j}]').replace(key+'=',f'[{j}]=')
                if name=='rotate':
                    s=s.replace(key,key+str(i))
            pieces.append('do '+s+' fs['+str(i+1)+']=cases.combat end')
        for h,exe in zip(['C','before','after'],sys.argv[1:4]):
            counts=[]
            for n in (0,1):
                code='local fs={}\n'+'\n'.join(pieces)+f'\nlocal s=0 for j=1,{n} do for i=1,32 do s=s+fs[i](17+i%7) end end print(s)'
                result=subprocess.check_output(['valgrind','-q','--tool=callgrind','--callgrind-out-file='+str(p),exe,'-E','-'],input=code,text=True)
                assert checks.setdefault(n,result)==result
                counts.append(int(p.read_text().split('summary: ')[1].split()[0]))
            w.writerow([name,h,round((counts[1]-counts[0])/32),result.strip()])
            out.flush()
