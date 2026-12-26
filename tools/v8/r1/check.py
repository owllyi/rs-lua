"""From repository root. Arguments are the archive and official lua path."""
import os,sys,subprocess as sp,hashlib
from pathlib import Path
d,c=map(Path,sys.argv[1:])
def check(cmd,phase=''):
    p=sp.run(cmd,capture_output=True,env=dict(os.environ,R1_PHASE=phase),timeout=60)
    if p.returncode: raise RuntimeError(cmd,phase,p.returncode,p.stderr[-300:])
    return p.stdout,hashlib.sha256(p.stderr).hexdigest()
def force(cmd,expected):
    a=check(cmd)
    assert a[0]==expected,(cmd,a[0][:100],expected[:100])
    for phase in ('before','issued','done'):
        assert check(cmd,phase)==a,(cmd,phase)
    print(cmd[-1],a[1][:12],flush=True)
for f in ('vm_compare vm_reentry vm_close_boundary vm_result_contract table_writes vm_iteration vm_debug_reread vm_control_trace vm_activation_trace vm_frame_lifetime vm_arith vm_open_upvalues vm_varargs').split():
    path='tests/'+f+'.lua'
    if f.endswith('_trace'):
        script=d/(f+'.lua')
        script.write_text("local t=coroutine.create(assert(loadfile('"+path+"'))) repeat local ok,v=coroutine.resume(t) assert(ok,v) until coroutine.status(t)=='dead' print('ok')")
        path=str(script)
    result=check([c,'-E',path])[0]
    for h in ['base','issued']:assert check([d/h,'-E',path])[0]==result,path
    force([d/'target/release/lua','-E',path],result)
for mode in ['incremental','generational']:
    for shape in ['record','array','empty']:
        for h in [c,d/'base',d/'issued']:
            check([h,'-E','tests/gc_short_tables.lua',mode,shape])
        script=d/'gc.lua'
        script.write_text(Path('tests/gc_short_tables.lua').read_text().replace('400000','1024').split('print(string.format')[0])
        force([d/'target/release/lua','-E',script,mode,shape],b'')
for name in ['y_hooks','resume_oom','fixed','hook_fetch','dump_reentry','same']:
    f='tests/c/'+name+'.c' if name!='same' else 'tools/v8/r1/same.c'
    hosts=[(c.parent/'liblua.a',c.parent),(next(d.glob('target/release/build/rs-lua/*/out/librs_lua*.a')),'src/c_api/include')]
    for lib,inc in hosts:
        sp.run(['cc','-O2','-I'+str(inc),'-Itests/c',f,lib,'-lm','-ldl','-lpthread','-o',d/name],check=True)
        if inc==c.parent: ref=check([d/name])[0]
        else:
            if name=='resume_oom':ref=check([d/name])[0]
            force([d/name],ref)
            (d/name).unlink()
