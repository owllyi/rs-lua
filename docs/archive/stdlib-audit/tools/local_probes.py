"""Three opt-in local tests in a disposable archive. Never run in a checkout."""
from pathlib import Path
root=Path("local/lab").resolve()
assert root.name=='lab' and root.parent.name=='local' and not (root/'.git').exists()
src=root/'src'
def edit(file,old,new):
    p=src/file
    original=p.read_text()
    assert original.count(old)==1
    p.write_text(original.replace(old,new))
def append(file,s):
    p=src/file
    original=p.read_text()
    assert 'audit_' not in original
    p.write_text(original+s)
append('libs/mod.rs',r'''
// Only enabled by an explicit diagnostic flag. State fixed for the process.
pub(super) fn audit_local() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var("RS_LUA_LOCAL").as_deref()==Ok("on"))
}
''')
edit('libs/ldblib.rs','    rooted_debug(s, gethook_inner)',r'''    if super::audit_local() && s.top_index()==s.base_index() && current_hook(s).is_none() {
        s.push(TValue::NIL);
        return Ok(1);
    }
    rooted_debug(s, gethook_inner)''')
edit('libs/loadlib.rs','''    fn module_key(&mut self) -> Lua<TValue> {
        let name = self.checked_string(1)?;
        self.string(text(&name))
''',r'''    fn module_key(&mut self) -> Lua<TValue> {
        let name = self.checked_string(1)?;
        // SAFETY: checked_string leaves the string rooted in argument 1.
        // Do not reuse names that require truncation at an embedded NUL.
        if super::audit_local() && let Some(p) = name.string() {
            let bytes = unsafe { string_view(p).as_bytes() };
            if bytes.len()<=32 && !bytes.contains(&0) { return Ok(name); }
        }
        self.string(text(&name))
''')
append('core/ltable.rs',r'''
impl Table {
    // No allocation, callbacks, new raw stores or resizing. Use the existing barrier.
    pub(crate) fn audit_copy(&mut self, alloc: Allocator, src:&Self, first:i64, last:i64, to:i64) -> bool {
        if !self.metatable.is_null() || !src.metatable.is_null() || first<1 || to<1 ||
            last<first || last as u64>src.asize() as u64 ||
            (to as u64)+(last-first) as u64>self.asize() as u64 { return false; }
        let start=(first-1) as usize;
        let dst=(to-1) as usize;
        for i in 0..=(last-first) as usize {
            let value=src.array_get(start+i);
            self.write_array(alloc,dst+i,value);
        }
        true
    }
}
''')
key='            // Explicit destinations can compare equal through __eq. Lua'
edit('libs/ltablib.rs',key,r'''            if super::audit_local() && let (Some(a),Some(b))=(src.table(),dst.table()) && a!=b {
                let alloc=self.state().allocator();
                // SAFETY: both are distinct rooted table arguments. The guarded
                // array loop never resizes, allocates, or calls Lua or the host.
                if unsafe { (*b).audit_copy(alloc,&*a,first,last,to) } {
                    self.state().push(dst);
                    return Ok(1);
                }
            }
'''+key)
