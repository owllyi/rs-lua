from pathlib import Path
p=Path('crates/lua-vm/src/vm.rs')
s=p.read_text()
a='tbl.try_get_int_into(c, reg_mut(base_ptr, a))'
assert s.count(a)==1
p.write_text(s.replace(a,'if exp&256!=0 {let v=tbl.get_int(c);if matches!(v,LuaValue::Nil){false}else{*reg_mut(base_ptr,a)=v;true}} else {'+a+'}'))
