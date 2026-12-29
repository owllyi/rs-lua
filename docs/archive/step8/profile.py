from pathlib import Path
vm=Path('crates/lua-vm/src/vm.rs')
cli=Path('crates/lua-cli/src/main.rs')
s=vm.read_text()
for i,(key,idx) in enumerate([('let raw_op = i.raw() & 0x7F;','raw_op as usize'),('if is_ipairs_raw || !tbl.has_metatable() {','128'),('if let Some(next) = tbl.try_add_int_short_str(&ks, imm) {','129')]):
 assert s.count(key)==1
 s=s.replace(key,key+' COUNTERS['+idx+'].fetch_add(1,std::sync::atomic::Ordering::Relaxed);')
vm.write_text(s+'''
pub static COUNTERS:[std::sync::atomic::AtomicU64;130]=[const {std::sync::atomic::AtomicU64::new(0)};130];
''')
cli.write_text(cli.read_text().replace('fn main() -> ExitCode {','''fn main() -> ExitCode {
 struct Dump;
 impl Drop for Dump {fn drop(&mut self){eprintln!("{:?}",lua_vm::vm::COUNTERS);}}
 let _dump=Dump;
'''))
