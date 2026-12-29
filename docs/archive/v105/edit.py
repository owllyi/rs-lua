from pathlib import Path
p=Path('src/libs/lbaselib.rs')
s=p.read_text().replace('unsafe fn register(l: *mut lua_State) -> Results {','''static FLAGS: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
fn enabled(bit:u8)->bool {FLAGS.load(std::sync::atomic::Ordering::Relaxed)&bit!=0}
unsafe fn register(l: *mut lua_State) -> Results {
let mode=std::env::var("RS_ITER").unwrap_or_default();
let bits=match mode.as_str(){"a"=>1,"i"=>2,"ia"=>3,_=>0};
FLAGS.store(bits,std::sync::atomic::Ordering::Relaxed);
if std::env::var_os("RS_REPORT").is_some(){eprintln!("iterator flags {bits}");}
''').replace('if let Some(i) = s.stack_value(2).and_then(TValue::as_integer)','if enabled(1) && let Some(i) = s.stack_value(2).and_then(TValue::as_integer)').replace('(IPairsAux, |l| unsafe { ipairsaux(l) })','(IPairsAux, |l| unsafe { if enabled(2){ipairsaux(l)}else{evaluate(l,Op::IPairsAux)} })').replace('(Next, |l| unsafe { next(&mut *l) })','(Next, |l| unsafe { if enabled(2){next(&mut *l)}else{evaluate(l,Op::Next)} })')
p.write_text(s)
