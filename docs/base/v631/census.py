"""Build a diagnostic copy of official Lua 5.5.1 from an existing Linux build."""
import csv,json,subprocess,sys,tempfile
from pathlib import Path
p=Path(sys.argv[1]).resolve()
src=(p/'lvm.c').read_text()
ops=['SETFIELD','SETI','SETTABLE','GETFIELD','GETI','GETTABLE','CALL','TFORCALL']
src=src.replace('void luaV_execute (', 'static unsigned long count631[11];\nvoid luaV_execute (')
for i,op in enumerate(ops):
    tag=f'vmcase(OP_{op}) {{'
    assert src.count(tag)==1
    src=src.replace(tag,tag+f' count631[{i}]++;')
    if i<3:
        j=src.index('if (hres == HOK)',src.index(tag))
        src=src[:j]+f'count631[{8+i}] += hres == HOK;\n'+src[j:]
src+='''
#include <stdio.h>
__attribute__((destructor)) static void report631(void){
 for(int i=0;i<11;i++) fprintf(stderr,"%lu ",count631[i]);
}
'''
suite=Path('../../../benchmarks/lua-suite/cases.lua').read_text()
with tempfile.TemporaryDirectory() as tmp,open('coverage.csv','w') as f:
    vm=Path(tmp)/'vm.c'
    vm.write_text(src)
    exe=Path(tmp)/'counter'
    subprocess.run(['cc','-O2','-DLUA_USE_LINUX','-I',p,vm,p/'lua.o',p/'liblua.a','-lm','-ldl','-o',exe],check=True)
    w=csv.writer(f,lineterminator='\n')
    w.writerow(['case',*ops,*[x+'_HOK' for x in ops[:3]]])
    for k,g in json.load(open('../v628/full/meta.json'))['cases'].items():
        if g in ('libraries','stress'):continue
        a=[]
        for n in [0,7]:
            code=f"local case,reps='{k}',{n}\n"+suite
            r=subprocess.run([exe,'-E','-'],text=True,input=code,capture_output=True,check=True)
            assert r.stdout.split()[:2]==subprocess.check_output([p/'lua','-E','-'],text=True,input=code).split()[:2]
            a.append(list(map(int,r.stderr.split())))
        assert len(a[0])==len(a[1])==11
        w.writerow([k,*[round((y-x)/7,2) for x,y in zip(*a)]])
