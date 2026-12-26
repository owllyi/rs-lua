"""Profile identical loop iterations by relative PC, separate from timing."""
from pathlib import Path
import subprocess as sp,sys,re
from collections import Counter
sys.path.insert(0,str(Path(__file__).resolve().parents[2]/'v7/P1.2'))
from hot import profile
from report import totals
root=Path(sys.argv[1])
for k,body in [('E7','v=v*0.97+(i%13-6)*0.01 x=x+v'),('E0','')]:
    for pad in (0,16,32,48):
        exe=root/f'vm{pad}'
        start=0x42000+pad
        traces=[]
        for n in (10000,20000):
            path=root/'trace.cg'
            source=f'local x,v=17.5,0.25; for i=1,{n} do {body} end;print(math.floor(x*1e6))'
            p=sp.run(['valgrind','--quiet','--tool=callgrind','--cache-sim=yes','--branch-sim=yes',
                      '--dump-instr=yes','--callgrind-out-file='+str(path),exe,'-E','-'],
                     input=source,capture_output=True,text=True,check=True)
            prof=profile(path)
            # Remove the PIE load bias using the executed function entry.
            entry=min(prof)
            assert entry%4096==pad
            traces.append((Counter({pc-entry:v for pc,v in prof.items()}),totals(path),p.stdout))
        a,b=traces
        if pad==0:exp=(a[2],b[2])
        assert exp==(a[2],b[2])
        counts={i:round(v/10000) for i,v in (b[0]-a[0]).items() if v>=5000}
        assert counts and min(counts)>=0 and max(counts)<0x68cf
        if pad==0: ref=counts
        assert counts==ref
        text=sp.check_output(['objdump','-d','-w','-j','.vm',exe],text=True)
        code={}
        for line in text.splitlines():
            pieces=line.split('\t')
            if len(pieces)>=3 and pieces[0].strip().endswith(':'):
                pc=int(pieces[0].strip()[:-1],16)
                if pc-start in counts:
                    code[pc-start]=(len(pieces[1].split()),pieces[2].split()[0])
        if pad==0: shape=code
        assert code==shape and code.keys()==counts.keys()
        lines=Counter()
        splits=Counter()
        for off,(length,op) in code.items():
            pc=start+off
            for line in range(pc//64,(pc+length-1)//64+1): lines[line]+=counts[off]
            for size in (32,64):
                if pc%size+length>size:
                    splits[size]+=counts[off]
                    if op.startswith('j'): splits['branch'+str(size)]+=counts[off]
        events=[round((b[1][s]-a[1][s])/10000,4) for s in ('Ir','Dr','Dw','Bc','Bi','I1mr','Bcm','Bim')]
        print(k,pad,sum(counts.values()),len(code),len(lines),max(Counter(x%64 for x in lines).values()),splits,events,flush=True)
