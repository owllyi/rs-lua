"""Apply only to isolated archive. The guard version measures zero-work delegation."""
from pathlib import Path
if Path('.git').exists(): raise SystemExit('use archive')
root=Path('src/core/lvm/runtime')
code=root/'code.rs'
exe=root/'execute.rs'
assert 'struct Issued' not in code.read_text()
with code.open('a') as out:
    out.write("""
#[must_use]
pub(super) struct Issued<'a>(Instruction, Code<'a>);
impl<'a> Issued<'a> {
    #[inline(always)]
    pub(super) fn new(word: Instruction, next: Code<'a>) -> Self {
        Self(word, next)
    }
    #[inline(always)]
    pub(super) fn delegate(self) -> (Instruction, Code<'a>) {
        (self.0, self.1)
    }
}
""")
s=exe.read_text()
anchor='                let op = i.op();'
assert s.count(anchor)==1
s=s.replace(anchor,"""                let issued = super::code::Issued::new(i, code);
                let i;
                (i, code) = issued.delegate();
"""+anchor)
exe.write_text(s)
