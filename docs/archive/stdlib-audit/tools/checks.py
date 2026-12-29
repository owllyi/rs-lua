import os,subprocess,hashlib,csv,resource,sys
from pathlib import Path
resource.setrlimit(resource.RLIMIT_CORE,(0,0))
a=Path.cwd();root=a/'lab'
tests='library_calls type_calls stdlib_formats stdlib_records os_format os_diagnostics package_search pattern_sets string_buffers scan_compare byte_ranges table_borders table_reserve vm_iteration vm_string_boundaries vm_reentry vm_nested_debug numeric_calls resume_arity call_switch lua/debug_options lua/debug_frames'.split()
targets={'C':os.environ['C'],'main':os.environ['B'],'switch':a/'bin/lua-switch','static':a/'bin/lua-static'}
failed=0
with open(a/'data/lua-checks.csv','w') as f:
    w=csv.writer(f);w.writerow('case role exit bytes sha256 equal_to_C'.split())
    for case in ['fixtures/inventory.lua','fixtures/edge.lua']+[f'tests/{x}.lua' for x in tests]:
        for role,exe in targets.items():
            p=subprocess.run([exe,'-E',a/case if case.startswith('fixtures') else case],cwd=root,capture_output=True,timeout=45)
            if role=='C':ref=p
            equal=(p.stdout,p.stderr)==(ref.stdout,ref.stderr)
            w.writerow([case,role,p.returncode,len(p.stdout),hashlib.sha256(p.stdout).hexdigest(),equal])
            if p.returncode!=0 or not equal:
                failed+=1; print(case,role,'FAIL',p.returncode,p.stderr[:350],p.stdout[:100],ref.stdout[:100],flush=True)
            for ext,data in (('stderr',p.stderr),('stdout',p.stdout)):
                if data and (len(data)<8192 or not equal): (a/'logs'/f'{Path(case).stem}-{role}.lua.{ext}').write_bytes(data)
        print(case,'checked',flush=True)
print('failures',failed);sys.exit(int(bool(failed)))
