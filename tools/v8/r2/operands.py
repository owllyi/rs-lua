def apply(d,s):
    t=d/'src/core/ltable.rs'
    src=t.read_text()
    pos=src.index('        let key = key.normalize_key();',src.index('fn luaH_pset('))
    end=src.index('        match slot {',pos)
    src=src[:pos]+'''        self.pset_shape(alloc,key,value,false,false)
    }
    #[inline(always)]
    pub(super) fn pset_shape(&mut self, alloc: Allocator, key: TValue, value: TValue, field: bool, integer: bool) -> SetResult {
        let key = key.normalize_key();
        let slot = if field && key.tt == LUA_VSHRSTR | 64 {
            self.short_slot(key)
        } else if integer && let Some(i) = key.array_index() && i < self.asize() {
            WriteSlot::Array(i)
        } else { self.write_slot(key) };
'''+src[end:]
    pos=src.index('        if self.capacity() == 0',src.index('fn write_slot('))
    end=src.index('    fn write_array',pos)
    src=src[:end]+'    #[inline(always)]\n    fn short_slot(&self,key:TValue) -> WriteSlot {\n'+src[pos:end].replace('self.main(key)','key.string_key_hash() as usize & (self.capacity()-1)')+src[end:]
    t.write_text(src)
    m=d/'src/core/ltm.rs'
    src=m.read_text()
    pos=src.index('    unsafe {',src.index('fn probe_set('))
    end=src.index('pub(crate) unsafe fn luaV_set',pos)
    src=src[:pos]+'''    unsafe { probe_shape(l,obj,key,value,false,false) }
}
#[inline(always)]
pub(super) unsafe fn probe_shape(l:*mut lua_State,obj:TValue,key:TValue,value:TValue,field:bool,integer:bool)->bool {
'''+src[pos:end].replace('luaH_pset(alloc, key, value)','pset_shape(alloc, key, value,field,integer)')+src[end:]
    src+='''
#[inline(always)]
pub(super) fn numeric_order(x:TValue,y:TValue,le:bool)->Option<bool> {
    use std::cmp::Ordering;
    let cmp=if let Some(a)=x.as_integer() {
        if let Some(b)=y.as_integer(){Some(a.cmp(&b))}else{int_float(a,y.as_float()?)}
    }else{
        let a=x.as_float()?;
        if let Some(b)=y.as_integer(){int_float(b,a).map(Ordering::reverse)}
        else{a.partial_cmp(&y.as_float()?)}
    };
    Some(cmp==Some(Ordering::Less)||le&&cmp==Some(Ordering::Equal))
}
'''
    m.write_text(src)
    s=s.replace('if !ltm::probe_set(l, object, key, value)', 'if !ltm::probe_shape(l,object,key,value,op==OP_SETFIELD,op==OP_SETI)')
    s=s.replace('                match op {','''                macro_rules! ordered {
                    ($x:expr,$y:expr,$le:expr) => {{
                        if let Some(v)=ltm::numeric_order($x,$y,$le) {
                            save!();
                            (*l).top.ptr=(*ci).top.ptr;
                            v
                        } else {protect!(ltm::luaV_order(l,$x,$y,$le))}
                    }};
                }
                match op {''',1)
    s=s.replace('protect!(ltm::luaV_order(l, x, y, op == OP_LE))','ordered!(x,y,op==OP_LE)')
    pos=s.index('protect!(ltm::luaV_order(\n')
    end=s.index('\n                            }',pos)
    return s[:pos]+'ordered!(left,right,matches!(op, OP_LEI | OP_GEI))'+s[end:]
