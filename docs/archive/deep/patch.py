from pathlib import Path
p=Path('crates/lua-vm/src/vm.rs')
s=p.read_text()
def sub(op,a,b):
 global s
 i=s.index('raw_op::'+op+' => {',s.index('fn execute_inner<'))
 j=s.index(a,i);assert j-i<2000
 s=s[:j]+b+s[j+len(a):]
i=s.index('    let vm_flags =',s.index('fn execute_inner<'))
s=s[:i]+'''    let exp:u32=std::env::var("LAB").unwrap_or_default().parse().unwrap_or_default();
'''+s[i:]
sub('SELF_', 'else if let (Some(mt), Some(idx_name)) =','else if exp & 1 != 0 {false} else if let (Some(mt), Some(idx_name)) =')
sub('CALL','if !HOOKED || state.hookmask == 0 {','if exp & 2 == 0 && (!HOOKED || state.hookmask == 0) {')
sub('CALL','if let LuaValue::LuaFn(callee_cl) = *reg_ref(base_ptr, a) {','if let (LuaValue::LuaFn(callee_cl),0) = (*reg_ref(base_ptr, a),exp&4) {')
sub('SETFIELD','if tbl.try_set_short_str_fast','if exp&8==0 && tbl.try_set_short_str_fast')
sub('SETTABLE','if tbl.try_update_nonnil_int','if exp&16==0 && tbl.try_update_nonnil_int')
sub('GETFIELD','if tbl.try_get_short_str_into','if exp&32!=0 {let v=tbl.get_short_str(&ks);if matches!(v,LuaValue::Nil){false}else{*reg_mut(base_ptr,a)=v;true}} else if tbl.try_get_short_str_into')
sub('GETTABLE','tbl.try_get_int_into(n, reg_mut(base_ptr, a))','if exp&64!=0 {let v=tbl.get_int(n);if matches!(v,LuaValue::Nil){false}else{*reg_mut(base_ptr,a)=v;true}} else {tbl.try_get_int_into(n, reg_mut(base_ptr, a))}')
sub('CALL','if let LuaValue::LightCFn(f) = *reg_ref(base_ptr, a) {','if let (LuaValue::LightCFn(f),0) = (*reg_ref(base_ptr, a),exp&128) {')
p.write_text(s)
