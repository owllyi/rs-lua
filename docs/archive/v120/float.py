from pathlib import Path
p=Path('crates/lua-vm/src/verify.rs');s=p.read_text()
a='    LuaProto::set_exec_code(proto, mode_bit, exec.into_boxed_slice());'
p.write_text(s.replace(a,'''    for (idx,ins) in exec.iter_mut().enumerate(){
 if (99..=104).contains(&(ins.raw()&127)){*ins=code[idx];}
 }
'''+a))
p=Path('crates/lua-vm/src/vm.rs');s=p.read_text();i=s.index('    let vm_flags =',s.index('fn execute_inner<'))
s=s[:i]+'''    let float_mask:u8=std::env::var("MODE").unwrap_or_default().parse().unwrap_or_default();
'''+s[i:]
a='quicken_float_arith(&cl.proto, pc_idx, mode_bit);'
assert s.count(a)==4
for op,bit in [('MULK',2),('ADD',1),('SUB',4),('MUL',8)]:
 i=s.index('if !HOOKED {',s.index('raw_op::'+op+' => {',s.index('fn execute_inner<')))
 assert a in s[i:i+220]
 s=s[:i]+s[i:].replace('if !HOOKED {',f'if !HOOKED && float_mask & {bit} != 0 {{',1)
p.write_text(s)
