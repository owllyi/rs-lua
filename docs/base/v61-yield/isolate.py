from pathlib import Path
p=Path('/tmp/v61host/src/c_api/shim/protect.c')
s=p.read_text()
assert s.count('    result=f(L);')==1
s=s.replace('    result=f(L);','''    extern int rs_co_yield(lua_State *);
    extern int rs_co_run(lua_State *,int);
    extern int measure_direct;
    if (measure_direct && f == rs_co_yield && active == &g) {
      result=rs_co_run(L,6);
      if (result == -LUA_YIELD && !g.forwarded && active==&g) {
        leave(&g);
        return result;
      }
      if (result<0) { g.status=g.forwarded ? g.forwarded : -result; RESTORE(g.env,1); }
    } else result=f(L);''')
p.write_text(s)
h=Path("host.rs").read_text().replace('fn main()', '#[unsafe(no_mangle)] pub static mut measure_direct:i32=0;\nfn main()').replace(' let mut l=', ' unsafe {measure_direct=std::env::var_os("DIRECT").is_some() as i32;}\n let mut l=')
Path('isolate.rs').write_text(h)
