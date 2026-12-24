"""Apply to a disposable copy of b42d675 only."""
from pathlib import Path
import sys
root=Path(sys.argv[1]).resolve()
if root==Path.cwd() or not (root/"Cargo.toml").exists():
    raise ValueError("provide a separate disposable checkout")
tm=root/"src/core/ltm.rs"
vm=root/"src/core/lvm/runtime/execute.rs"
s=tm.read_text()
a=s.index("pub(crate) unsafe fn luaV_set(")
b=s.index("            if hop == MAXTAGLOOP",a)
s=s[:a]+"""// Same rooted operands as luaV_set. luaH_pset neither allocates nor
// reenters Lua and performs the existing write barrier on hits.
#[inline(always)]
pub(super) unsafe fn probe_set(l:*mut lua_State,obj:TValue,key:TValue,value:TValue)->bool {
    unsafe {
        if let Some(t)=obj.table() {
            let alloc=(*(*l).global).alloc;
            return !matches!((*t).luaH_pset(alloc,key,value),SetResult::Miss);
        }
        false
    }
}

pub(crate) unsafe fn luaV_set(l:*mut lua_State,obj:TValue,key:TValue,value:TValue)->VmResult<()> {
    unsafe {
        if probe_set(l,obj,key,value) { Ok(()) }
        else { finish_set(l,obj,key,value) }
    }
}

// The first object already missed. No callback or GC between probe and finish.
pub(super) unsafe fn finish_set(
    l:*mut lua_State, mut obj:TValue, key:TValue, value:TValue,
)->VmResult<()> {
    unsafe {
        for hop in 0..=MAXTAGLOOP {
            if hop!=0 && probe_set(l,obj,key,value) {return Ok(())}
            let table=obj.table();
"""+s[b:]
old="                        protect!(ltm::luaV_set(l, object, key, value));"
assert vm.read_text().count(old)==1
tm.write_text(s)
vm.write_text(vm.read_text().replace(old,"""                        if !ltm::probe_set(l, object, key, value) {
                            protect!(ltm::finish_set(l, object, key, value));
                        }"""))
