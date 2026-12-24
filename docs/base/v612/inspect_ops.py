"""Linux x86-64, Callgrind and GNU objdump. Arguments: luac C before write jump both, or luac fields."""
from collections import Counter
from pathlib import Path
import csv,re,subprocess,sys,tempfile
luac,*bins=sys.argv[1:]
second=len(bins)==1
ops=dict(MOVE='x=y',GEI='if x>=20 then x=0 end',TEST='if not x then x=0 end',
         SETI='t[1]=y',SETFIELD='t.e=y',GETFIELD='x=t.e')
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
with tempfile.TemporaryDirectory() as tmp,open('fields.csv' if second else 'trace.csv','w') as out:
    w=csv.writer(out,lineterminator='\n')
    w.writerow(['host','op','self','instructions','stack_mem','calls','jumps','other_mem','rest'])
    for host,exe in zip(['fields'] if second else ['C','before','write','jump','both'],bins,strict=True):
        asm={}
        for l in subprocess.check_output(['objdump','-d','--no-show-raw-insn',exe],text=True).splitlines():
            m=re.match(r'\s*([a-f0-9]+):\s+(.+)',l)
            if m: asm[int(m[1],16)]=m[2]
        for op,stmt in ops.items():
            if op not in ('SETFIELD','SETI','GETFIELD','MOVE'): continue
            samples=[]
            for copies in (1,9):
                code='local x,y,t=1,2,{2,e=2} for i=1,4096 do '+(stmt+' ')*copies+'end print(x,t.e,t[1])'
                bc=subprocess.check_output([luac,'-o','-','-'],input=code.encode())
                samples.append(sample(exe,bc,Path(tmp)/'out'))
            (a,s,r),(b,t,z)=samples
            assert r==z
            groups={}
            with open(Path('.')/(host+op+'.asm'),'w') as detail:
                for key,n in sorted((b-a).items()):
                    if n<16000: continue
                    fn,addr=key
                    x=asm[addr]
                    k=round(n/32768)
                    cat=1 if x.startswith('call') else 2 if x.startswith('j') else 4 if x.startswith('lea') else 0 if '%rsp)' in x else 3 if '(' in x else 4
                    groups.setdefault(fn,Counter())[cat]+=k
                    print(fn,k,hex(addr),x,file=detail)
            total=sum(map(sum,(g.values() for g in groups.values())))
            assert abs(total-(t-s)/32768)<1
            print(host,op,total,round((t-s)/32768,2),flush=True)
            for fn,g in groups.items():
                w.writerow([host,op,fn,sum(g.values()),*[g[i] for i in range(5)]])
            out.flush()
