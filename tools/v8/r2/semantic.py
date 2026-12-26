from pathlib import Path
import sys,subprocess as sp
d,c=map(Path,sys.argv[1:])
hosts=[c,d/'base',d/'A',d/'B',d/'AB']
def check(args,exact=True):
    result=[]
    for h in hosts:
        p=sp.run([h,'-E',*args],capture_output=True,timeout=60)
        if p.returncode:raise RuntimeError(h,args,p.stderr[-400:])
        result.append(p.stdout)
    assert not exact or len(set(result))==1,(args,result)
    print(*args,'OK')
for f in 'vm_compare vm_reentry vm_close_boundary vm_result_contract table_writes vm_iteration vm_debug_reread vm_frame_lifetime vm_arith vm_open_upvalues vm_varargs vm_tables vm_values vm_control vm_arith_matrix'.split():
    check(['tests/'+f+'.lua'])
for mode in ['incremental','generational']:
    for shape in ['empty','record','array']:
        check(['tests/gc_short_tables.lua',mode,shape],False)
