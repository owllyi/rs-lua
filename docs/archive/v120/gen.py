from pathlib import Path
import sys
mode=sys.argv[1]
def edit(p,a,b):
 p=Path('src/core/'+p+'.rs');s=p.read_text();assert s.count(a)==1,a;p.write_text(s.replace(a,b))
ip=mode.startswith('i')
if ip:
 a='ldo::call_yieldable(l, 2, stage.c() as i32)?;'
 b='''#[cfg(all(feature="rust-api",feature="c-api"))]
 let done=stage.c()==2 && events==0 && crate::core::lresume::leaf(l,(*l).top.ptr.sub(3))?;
 #[cfg(not(all(feature="rust-api",feature="c-api")))]
 let done=false;
 if !done {'''+a+'}'
else:
 a='match ldo::prepare_call(l, func, c as i32 - 1)? {'
 b='''#[cfg(all(feature="rust-api",feature="c-api"))]
 if b==2 && c==2 && events==0 && crate::core::lresume::leaf(l,func)? {refresh!();continue;}
 '''+a
 edit('lstring','    fn lookup_short(','''    #[cfg(all(feature="rust-api",feature="c-api"))]
 pub(crate) fn type_hit(&mut self, bytes:&[u8])->Option<TValue>{
 self.lookup_short(luaS_hash(bytes,self.seed()),bytes)
 }
    fn lookup_short(''')
edit('lvm/runtime/execute',a,b)
q='''#[cfg(all(feature="rust-api",feature="c-api"))]
#[inline(never)]
pub(super) unsafe fn leaf(l:*mut lua_State,func:StkId)->VmResult<bool>{
 unsafe{
 let f=(*func).get();
 if f.tt!=LUA_VLCF || !std::ptr::fn_addr_eq(f.value.f,crate::libs::lbaselib::WRAP as lua_CFunction) || (*l).hookmask!=0 || (*(*l).ci).next.is_null() || !ldo::can_replace(l,func) || (*l).stack_last.ptr.offset_from((*l).top.ptr)<=LUA_MINSTACK as isize {return Ok(false)}
 MODE
 EVAL
 let ci=(*(*l).ci).next;
 INC
 FRAME
 DEC
 Ok(true)
 }
}
'''
ev='''if (*l).ncalls & 65535 >=199 {return Ok(false)}
 let Some(t)=(*func.add(1)).get().table() else{return Ok(false)};
 let Some(i)=(*func.add(2)).get().as_integer() else{return Ok(false)};
 let i=i.wrapping_add(1);
 let Some(v)=(*t).array_value(i) else{return Ok(false)};
 if v.tt==LUA_TNIL{return Ok(false)}
 let k=crate::defs::lobject::TValue::integer(i);''' if ip else '''if (*l).gc_due(){return Ok(false)}
 let name=crate::core::lapi::type_name(((*func.add(1)).get().tt&15).into()).to_bytes();
 let Some(v)=(*l).type_hit(name) else{return Ok(false)};'''
frame='''(*ci).func.ptr=func; (*ci).top.ptr=(*l).top.ptr.add(LUA_MINSTACK);
 (*ci).state=FrameState{host:HostFrame{k:None,ctx:0,old_errfunc:0}};
 (*ci).transfer=Transfer{nres:0}; (*ci).status=CallInfo::C | WANT;
 (*l).ci=ci;
 PUSH
 finish(l,ci,NRES)?;
'''.replace('WANT','3' if ip else '2').replace('NRES','2' if ip else '1').replace('PUSH',('(*l).push(k);' if ip else '')+'(*l).push(v);')
fast=('(*func).set(k); (*func.add(1)).set(v); (*l).top.ptr=func.add(2);' if ip else '(*func).set(v); (*l).top.ptr=func.add(1);')
switch='''static M:std::sync::LazyLock<u8>=std::sync::LazyLock::new(||std::env::var("MODE").unwrap_or_default().parse().unwrap_or(0));
 let m=*M; if m==0{return Ok(false)}'''
q=q.replace('WRAP','IPairsAux' if ip else 'Type').replace('EVAL',ev).replace('INC','(*l).ncalls+=1;' if ip else '').replace('DEC','(*l).ncalls-=1;' if ip else '')
if mode.endswith('sw'):q=q.replace('MODE',switch).replace('FRAME','if m==1{'+frame+'}else{'+fast+'}')
else:q=q.replace('MODE','').replace('FRAME',fast).replace('let ci=(*(*l).ci).next;','')
edit('lresume','pub(crate) const FORWARD',q+'\npub(crate) const FORWARD')
