import sys,subprocess,tempfile,re
from pathlib import Path
sys.path[:0]=['../v632']
exec(Path('../v633/run.py').read_text().split("if os.getenv('IR')")[0])
with tempfile.TemporaryDirectory() as tmp:
    for h,exe in [('C',c),('V6',v),('trial',b)]:
        counts=[]
        for name in ('empty','one'):
            samples=[]
            for n in (100,10100):
                a,t,r=sample(exe,build(name,n),Path(tmp)/'cg')
                check(r,name,n)
                samples.append(a)
            counts.append(samples[1]-samples[0])
        path=counts[1]-counts[0]
        asm={}
        for line in subprocess.check_output(['objdump','-d','--no-show-raw-insn',exe],text=True).splitlines():
            m=re.match(r'\s*([a-f0-9]+):\s+(.+)',line)
            if m:asm[int(m[1],16)]=m[2].split(' <')[0]
        for (fn,addr),n in sorted(path.items()):
            if fn in ['luaV_execute','resolve_other','poscall','finish'] and n>5000:
                print(h,fn,round(n/10000),hex(addr),asm[addr])
