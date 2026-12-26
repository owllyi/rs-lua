"""Check V6 common loop coverage on reduced public tests. Retain only counters."""
import sys,subprocess as sp,os,tempfile
from pathlib import Path
sys.path.insert(0,str(Path(__file__).resolve().parents[2]/'v7/P1.2'))
from hot import profile
bench=Path(sys.argv[1])
with tempfile.TemporaryDirectory() as tmp:
    dest=Path(tmp)
    for k in ('loops','nbody','fib'):
        text=(bench/(k+'.lua')).read_text()
        rows=[]
        for n in (1,2):
            src=text.replace('30000000',str(6000*n)).replace('5000000',str(1000*n)).replace('500000 do',str(100*n)+' do').replace('fib(35)',f'fib({17+n})')
            binary=dest/'input.bin'
            sp.run([Path(os.environ['C']).with_name('luac'),'-s','-o',binary,'-'],input=src,text=True,check=True)
            cg=dest/'vm.cg'
            sp.check_output(['valgrind','--quiet','--tool=callgrind','--dump-instr=yes','--callgrind-out-file='+str(cg),os.environ['V'],binary,str(n)])
            d=profile(cg)
            total=next(int(s.split()[1]) for s in cg.read_text().splitlines() if s.startswith('totals:'))
            common=sum(v for pc,v in d.items() if 0xbdc50<=pc<=0xbdc62 or 0xbdd20<=pc<=0xbdd45)
            if not common:raise ValueError('expected frozen V6 addresses')
            rows.append((total,sum(d.values()),common))
        print(k,*[y-x for x,y in zip(*rows)])
