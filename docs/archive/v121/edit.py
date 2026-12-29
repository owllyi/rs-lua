from pathlib import Path
import sys
h=sys.argv[1];p=Path('src/core/lvm/runtime/execute.rs')
s=p.read_text()
if h in ('guard','switch'):
 a='if b == 2 && c == 2 && events == 0 && crate::core::lresume::leaf(l, func)?'
 cond='(*func).get().tt == LUA_VLCF'
 if h=='switch':
  s=s.replace('let mut trap = (*l).hookmask;', '''static MODE: std::sync::LazyLock<u8> = std::sync::LazyLock::new(||std::env::var("MODE").unwrap_or_default().parse().unwrap_or(0));
 let mode = *MODE;
 let mut trap = (*l).hookmask;''')
  cond='(mode == 1 || (mode == 2 && (*func).get().tt == LUA_VLCF))'
 assert a in s
 s=s.replace(a,'if b==2 && c==2 && events==0 && '+cond+' && crate::core::lresume::leaf(l,func)?')
else:
 for which,op,kind,y,sign in [('a','ADD','ADD','read!(i.c())','+'),('m','MULK','MUL','constant!(i.c())','*')]:
  if which not in h:continue
  a=f'OP_{op} => arith!(OP_{kind}, read!(i.b()), {y}),'
  assert a in s
  s=s.replace(a,f'''OP_{op} => {{
    let x=read!(i.b());
    let y={y};
    if let (Some(lf),Some(rf))=(x.as_float(),y.as_float()) {{
        jump!(1);
        store!(i.a(),TValue::float(lf {sign} rf));
    }} else {{
        arith!(OP_{kind},x,y);
    }}
 }}''')
p.write_text(s)
