"""Apply to a disposable, fresh 544316e export only."""
from pathlib import Path
import sys
if Path('.git').exists() or not Path('../gcc').is_symlink():
    raise ValueError('expected isolated export')
def edit(file,old,new):
    p=Path('src')/file
    s=p.read_text()
    if s.count(old)!=1: raise ValueError(old)
    p.write_text(s.replace(old,new))

old='result_string(s, type_name((v.tt & 15).into()).to_bytes())?'
if sys.argv[1]=='cache':
    edit('libs/lbaselib.rs',old,'''let name = type_name((v.tt & 15).into());
            #[cfg(feature = "c-api")]
            {
                // SAFETY: static NUL-terminated name, same GC-safe point as result_string.
                unsafe { s.luaS_new(name.as_ptr()) }.ok_or_else(|| memory(s))?
            }
            #[cfg(not(feature = "c-api"))]
            { result_string(s, name.to_bytes())? }''')
elif sys.argv[1]=='pre':
    edit('core/lstate.rs','    pub(super) seed: u32,','    pub(super) seed: u32,\n    pub(super) name_hash: [u32;9],')
    edit('core/lstate.rs','            seed,\n            gcmarked:', '''            seed,
            name_hash: std::array::from_fn(|i| super::lstring::luaS_hash(
                super::lapi::type_name(i as i32).to_bytes(),seed)),
            gcmarked:''')
    edit('core/lstring.rs','    fn strings(&mut self)', '''    pub(crate) fn type_string(&mut self, tag:u8) -> Option<TValue> {
        let bytes = super::lapi::type_name(tag.into()).to_bytes();
        // SAFETY: same live global as seed(), only a copied integer escapes.
        if let Some(hash) = unsafe { &(*self.global).name_hash }.get(tag as usize).copied() {
            if let Some(v) = self.lookup_short(hash, bytes) { return Some(v); }
        }
        self.api_string(bytes)
    }
    fn strings(&mut self)''')
    edit('libs/lbaselib.rs',old,'s.type_string(v.tt & 15).ok_or_else(|| memory(s))?')
else:
    raise ValueError('unknown variant')
