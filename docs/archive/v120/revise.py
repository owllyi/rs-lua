from pathlib import Path
import sys
ip=sys.argv[1]=='ri'
p=Path('src/core/ldo.rs')
s=p.read_text()
a='            return lresume::invoke(l, ci, slot, callback, *status).map(Resolution::Returned);'
ev='''let Some(t)=(*func.add(1)).get().table() else{return false};
 let Some(i)=(*func.add(2)).get().as_integer() else{return false};
 let i=i.wrapping_add(1);
 let Some(v)=(*t).array_value(i) else{return false};
 if v.tt==LUA_TNIL{return false}
 (*func).set(crate::defs::lobject::TValue::integer(i));
 (*func.add(1)).set(v);''' if ip else '''if (*l).gc_due(){return false}
 let name=crate::core::lapi::type_name(((*func.add(1)).get().tt&15).into()).to_bytes();
 let Some(v)=(*l).type_hit(name) else{return false};
 (*func).set(v);'''
n='2' if ip else '1'
b='''            #[cfg(all(feature="rust-api",feature="c-api"))]
 if *status==1+N && std::ptr::fn_addr_eq(callback,crate::libs::lbaselib::WRAP as crate::ffi::lua::lua_CFunction) && try_leaf(l,slot){
 return Ok(Resolution::Returned(N))
 }
'''.replace('N',n).replace('WRAP','IPairsAux' if ip else 'Type')
s=s.replace(a,b+a)
a='// Reentry and argument expansion'
s=s.replace(a,'''// The caller has already saved the PC, checked depth, reserved the
// stack and acquired the successor. Only rooted non-allocating hits qualify.
#[cfg(all(feature="rust-api",feature="c-api"))]
#[inline(never)]
unsafe fn try_leaf(l:*mut lua_State,func:StkId)->bool{
 unsafe{
 let caller=(*l).ci;
 if (*l).top.ptr.offset_from(func)!=1+NUM || (*l).hookmask!=0 || !(*caller).is_lua() || (*caller).state.lua.trap!=0 || (*func).get().tt!=crate::ffi::lua::LUA_VLCF || !can_replace(l,func){return false}
 let Some(cl)=(*(*caller).func.ptr).get().lua_closure() else{return false};
 if (*(*cl).prototype).publication.events()!=0{return false}
 EVAL
 (*l).top.ptr=func.add(NUM);
 true
 }
}

'''.replace('NUM',n).replace('EVAL',ev)+a)
p.write_text(s)
p=Path('src/core/lvm/validate.rs');p.write_text(p.read_text().replace('pub(super) fn events','pub(in crate::core) fn events'))
if not ip:
 p=Path('src/core/lstring.rs')
 p.write_text(p.read_text().replace('    fn lookup_short(','''    #[cfg(all(feature="rust-api",feature="c-api"))]
 pub(crate) fn type_hit(&mut self, bytes:&[u8])->Option<TValue>{
 self.lookup_short(luaS_hash(bytes,self.seed()),bytes)
 }
    fn lookup_short('''))
