import sys,subprocess,tempfile,csv
from pathlib import Path
with tempfile.TemporaryDirectory() as tmp:
    for h,exe in zip(['C','full'],sys.argv[1:],strict=True):
        for k in ['abs','type','lua','ast']:
            f={'abs':'math.abs','type':'type','lua':'function(x) return x end','ast':'type'}[k]
            program=f'local f={f} local y for i=1,102300 do y=f(i) end assert(y)'
            if k=='ast':
                program='local function eval(x) if type(x)=="number" then return x end return eval(x[1])+eval(x[2]) end for j=1,100 do local t=j for i=1,9 do t={t,t} end assert(eval(t)==512*j) end'
            p=Path(tmp)/'cg'
            subprocess.run(['valgrind','--tool=callgrind','-q','--callgrind-out-file='+str(p),exe,'-E','-'],input=program,text=True,check=True)
            out=subprocess.check_output(['callgrind_annotate','--auto=no',str(p)],text=True)
            import re
            for line in [s for s in out.splitlines() if re.match(r'^\s*[\d,]+\s+\(',s) and 'PROGRAM TOTALS' not in s][:12]:
                count,tail=line.strip().split(' ',1)
                print(h,k,round(int(count.replace(',',''))/102300,2),tail.split('%)')[-1].split(' [')[0].split('/')[-1].strip())
