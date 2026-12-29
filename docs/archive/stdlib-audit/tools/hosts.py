import os,subprocess,hashlib,csv,resource,sys
from pathlib import Path
resource.setrlimit(resource.RLIMIT_CORE,(0,0))
a=Path.cwd();root=a/'lab'
os.chdir(root)
rows=[]
cases='baselib mathlib tablelib utf8lib stringlib package package_dl corolib oslib iolib debuglib debug_options debug_frames library_steps register check buffer warning loadfile hook_returns hook_error coroutine_boundary aux_retry io_pressure hook_lookup'.split()
targets={'C':Path(os.environ['LUA_SRC'])/'liblua.a','main':Path(os.environ['R'])/'target/release/librs_lua.a','static':a/'bin/lib-static.a'}
assert all(t.exists() for t in targets.values())
subprocess.run('make target/host/callback.so target/host/pkgprobe.so target/host/pkgconsumer.so'.split(),check=True)
for stem in cases:
    for role,archive in targets.items():
        out=a/'bin'/f'{stem}-{role}'
        subprocess.run(['cc','-std=c11','-Wall','-Wextra','-Werror','-O2','-Isrc/c_api/include',f'tests/c/{stem}.c',archive,'-Wl,--export-dynamic','-ldl','-lm','-lpthread','-o',out],check=True)
        proc=subprocess.run([out],capture_output=True,timeout=45)
        if role=='C': ref=proc
        same=proc.stdout==ref.stdout
        rec=[stem,role,proc.returncode,len(proc.stdout),hashlib.sha256(proc.stdout).hexdigest(),same]
        rows.append(rec)
        for ext,content in (('stdout',proc.stdout),('stderr',proc.stderr)):
            if content: (a/'logs'/f'{stem}-{role}.{ext}').write_bytes(content)
        print(stem,role,'status',proc.returncode,'stdout_eq',same,proc.stderr[:130],flush=True)
with open(a/'data/hosts.csv','w') as f:
    w=csv.writer(f);w.writerow('case role exit bytes sha256 equal_to_C'.split());w.writerows(rows)
if any(r[2]!=0 or not r[-1] for r in rows):sys.exit(1)
