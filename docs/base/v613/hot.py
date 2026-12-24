from collections import Counter
from pathlib import Path
import csv,re,subprocess,sys,tempfile
def sample(exe,bc,path):
    result=subprocess.check_output(['valgrind','-q','--tool=callgrind','--dump-instr=yes',
        '--compress-pos=no','--compress-strings=no','--callgrind-out-file='+str(path),exe,'-E','-'],input=bc)
    data=path.read_text()
    counts=Counter()
    skip=False
    for line in data.splitlines():
        if line.startswith('fn='):
            fn=line[3:].split("'")[0].split('::')[-1]
        if line.startswith('0x'):
            if not skip:
                addr,_,n=line.split()
                counts[fn,int(addr,16)]+=int(n)
            skip=False
        if line.startswith('calls='):
            skip=True
    return counts,int(data.split('summary: ')[1].split()[0]),result
luac,*bins=sys.argv[1:]
with tempfile.TemporaryDirectory() as tmp, open('hot.csv','w') as f:
    w=csv.writer(f,lineterminator='\n')
    w.writerow(['host','loop','offset','weight','asm'])
    for host,exe in zip(['C','before','write','jump','both','split'],bins,strict=True):
        asm={}
        for l in subprocess.check_output(['objdump','-d','--no-show-raw-insn',exe],text=True).splitlines():
            m=re.match(r'\s*([a-f0-9]+):\s+(.+)',l)
            if m: asm[int(m[1],16)]=m[2].split(' <')[0].split(' #')[0].strip()
        for k,body in [('add','s=s+i'),('read','s=s+t[1]'),('empty',''),('add4','s=s+i s=s+i s=s+i s=s+i')]:
            code=f'local s,t=0,{{1,e=2}} local start=os.clock() for i=1,16384 do {body} end print(s)'
            bc=subprocess.check_output([luac,'-o','-','-'],input=code.encode())
            counts,_,result=sample(exe,bc,Path(tmp)/'out')
            assert int(result)=={'add':134225920,'read':16384,'empty':0,'add4':536903680}[k]
            for (fn,addr),n in sorted(counts.items()):
                if n>=16000 and fn=='luaV_execute':
                    w.writerow([host,k,hex(addr),round(n/16384),asm[addr]])
            f.flush()
