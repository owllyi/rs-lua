"""Use real suite paths, count instruction boundaries without timing the simulator."""
from pathlib import Path
import sys,subprocess as sp
sys.path.insert(0,str(Path(__file__).resolve().parents[2]/'v7/P1.2'))
from hot import profile
source=(Path(__file__).resolve().parents[3]/'benchmarks/lua-suite/cases.lua').read_text()
a,b=map(Path,sys.argv[1:])
checks={}
for root in (a,b):
    exe=root/'vm0'
    asm=sp.check_output(['objdump','-dw','-j','.vm',exe],text=True)
    ins={}
    for line in asm.splitlines():
        fields=line.split('\t')
        if len(fields)>=3 and fields[0].strip().endswith(':'):
            ins[int(fields[0].strip()[:-1],16)]=(len(fields[1].split()),fields[2].split()[0])
    start=min(ins)
    for case in ('motion','matrix'):
        counts=[]
        for n in (7,14):
            path=b/'phase.cg'
            out=sp.check_output(['valgrind','--quiet','--tool=callgrind','--dump-instr=yes',
                                 '--callgrind-out-file='+str(path),exe,'-E','-'],
                                input=f"local case,reps='{case}',{n}\n"+source,text=True).split()[:2]
            if checks.setdefault((case,n),out)!=out:raise ValueError(out)
            counts.append(profile(path))
        entry=min(counts[0])
        if entry%4096 or entry!=min(counts[1]):raise ValueError(entry)
        delta={pc-entry+start:v for pc,v in (counts[1]-counts[0]).items() if v>=7}
        print(root.name,case,'Ir',sum(delta.values()),'nops',sum(v for pc,v in delta.items() if 'nop' in ins[pc][1]))
        for p in (0,16,32,48):
            splits=[]
            for width in (16,32,64):
                splits.append(round(100*sum(v for pc,v in delta.items() if (pc+p)%width+ins[pc][0]>width)/sum(delta.values()),2))
            print(p,*splits)
