import csv,sys,tempfile,subprocess,hashlib,json
from pathlib import Path
sys.path.insert(0,'../v632')
from cg import sample
p=Path(sys.argv[1]).resolve()
v=sys.argv[2]
meta=json.load(open('../v628/full/meta.json'))
assert hashlib.sha256(Path(v).read_bytes()).hexdigest()==meta['hosts']['V6']
suite=Path('../../../benchmarks/lua-suite/cases.lua').read_text()
with tempfile.TemporaryDirectory() as tmp,open('results.csv','w') as f:
    d=Path(tmp)
    s=(p/'lvm.c').read_text()
    target='updatetrap(ci);  /* C call; nothing else to be done */'
    assert s.count(target)==1
    s=s.replace('void luaV_execute (','static unsigned long returns635, traps635;\nvoid luaV_execute (')
    s=s.replace(target,'{ updatetrap(ci); returns635++; traps635 += (trap != 0); }')
    s=s.replace('static unsigned long returns635, traps635;', 'static unsigned long returns635, traps635, iters635, itraps635;')
    tag='updatestack(ci);  /* stack may have changed */'
    j=s.index(tag,s.index('vmcase(OP_TFORCALL)'))
    s=s[:j]+'iters635++; itraps635 += (trap != 0); '+s[j:]
    s+='\n#include <stdio.h>\n__attribute__((destructor)) static void dump635(void){fprintf(stderr,"%lu %lu %lu %lu",returns635,traps635,iters635,itraps635);}\n'
    (d/'vm.c').write_text(s)
    subprocess.run(['cc','-O2','-DLUA_USE_LINUX','-I',p,d/'vm.c',p/'lua.o',p/'liblua.a','-lm','-ldl','-Wl,-E','-o',d/'counter'],check=True)
    subprocess.run(['cc','-O2','-shared','-fPIC','-I',p,'grow.c','-o',d/'probe.so'],check=True)
    w=csv.writer(f,lineterminator='\n')
    w.writerow(['case','runs','C_host_returns','C_traps','C_iter','C_iter_traps','V6_host_branch','V6_restore','V6_iter','V6_iter_restore','CALL_block','TFOR_block','V6_Ir','blocks_pct'])
    for k in ['constant','grow','hook','line','combat','path','ast','pool','events','scheduler','behavior']:
        probe=k in ('constant','grow','hook','line')
        reps=1000 if probe else 7
        rows=[]
        for n in (0,reps):
            if probe:
                code=f"""
local f=assert(package.loadlib('{d}/probe.so','probe'))
local function hook() end
if '{k}'=='hook' then debug.sethook(hook,'c') end
if '{k}'=='line' then debug.sethook(hook,'l') end
local x=7
for i=1,{n} do
 local y=f(i,'{k}'=='grow')
 x=x+y
end
debug.sethook()
assert(x==7+{n}*({n}+1)//2)
print(x,7)
"""
            else:code=f"local case,reps='{k}',{n}\n"+suite
            bc=subprocess.check_output([p/'luac','-s','-o','-','-'],input=code.encode())
            ref=subprocess.run([d/'counter','-E','-'],input=bc,capture_output=True,check=True)
            a,t,r=sample(v,bc,d/'cg')
            assert r.split()[:2]==ref.stdout.split()[:2]
            def block(lo,hi):
                return sum(k for (fn,x),k in a.items() if fn=='luaV_execute' and lo<=x<=hi)
            rows.append([*map(int,ref.stderr.split()),a['luaV_execute',0xba01a],a['luaV_execute',0xbde00],a['luaV_execute',0xb91cc],a['luaV_execute',0xb91e0],block(0xbde00,0xbde5f),block(0xb91e0,0xb9232),t])
        result=[y-x for x,y in zip(*rows)]
        assert result[0]==result[4]==result[5] and result[2]==result[6]==result[7]
        assert result[8]==22*result[5] and result[9]==19*result[7]
        w.writerow([k,reps,*result,round(100*(result[-3]+result[-2])/result[-1],3)])
        f.flush()
