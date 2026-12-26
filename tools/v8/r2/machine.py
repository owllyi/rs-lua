"""Count selected *dynamic* instruction forms in the VM. No PMU inference."""
import csv,sys,os,re,subprocess as sp
from collections import Counter
from pathlib import Path
sys.path[:0]=['tools/v8/r0','benchmarks/lua-suite']
from inputs import workloads,run
from run import SOURCE
d=Path(sys.argv[1])
w=csv.writer(sys.stdout,lineterminator='\n')
w.writerow(['host','case','vm_Ir','test2','rsp','indirect_jumps','calls','conditional'])
for h in ['base','A','B','AB']:
    exe=d/h
    name,=[x.split()[-1] for x in sp.check_output(['nm',exe],text=True).splitlines() if x.endswith('12luaV_execute')]
    asm=sp.check_output(['objdump','-d','--no-show-raw-insn','--disassemble='+name,exe],text=True)
    op={int(a,16):s.split('#')[0].strip() for a,s in re.findall(r'^\s*([0-9a-f]+):\s+(.+)$',asm,re.M)}
    for k in ('E7','field','combat','matrix','motion','closure'):
        counts=Counter()
        for reps,sign in [(2,-1),(4,1)]:
            path=d/'dyn.cg'
            cases=workloads(SOURCE,reps)
            args=[os.environ['VG'],'--tool=callgrind','--dump-instr=yes','--compress-pos=no','--callgrind-out-file='+str(path)]
            assert run(cases,exe,k,*args)[0]==run(cases,d/'base',k)[0]
            skip=False
            for line in path.read_text().splitlines():
                if line.startswith('calls='):skip=True
                if not line.startswith('0x'):continue
                addr,_,n=line.split()[:3]
                a=int(addr,16)
                if not skip and a in op:counts[a]+=sign*int(n)
                skip=False
        if k=='field':
            for a,v in counts.items():
                if v and op[a].startswith('call'):
                    print(h,hex(a),v,op[a],file=sys.stderr)
        def count(pattern):return sum(v for a,v in counts.items() if re.search(pattern,op[a]))
        w.writerow([h,k,sum(counts.values()),count(r'^test\s+\$0x2,%'),count(r'\(%rsp'),count(r'^jmp\s+\*'),count('^call'),count('^j(?!mp)')])
        sys.stdout.flush()
