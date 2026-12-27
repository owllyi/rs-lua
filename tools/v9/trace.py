"""Instrument an unpacked clean disposable source copy. Write first 64k dispatches."""
from pathlib import Path
import sys
root = Path(sys.argv[1]).resolve()
if root == Path(__file__).resolve().parents[2] or (root / '.git').exists():
    raise SystemExit('Use a disposable copy')
p = root/'src/core/lvm/runtime/execute.rs'
s = p.read_text()
key = '                let op = i.op();'
assert s.count(key)==1 and 'V9_TRACE' not in s
p.write_text(s.replace(key,key+'''
                V9_TRACE.with(|v| {
                    let mut v = v.borrow_mut();
                    if v.0.len() < 65536 {v.0.push(i.0);}
                });''')+'''
struct Words(Vec<u32>);
impl Drop for Words {
    fn drop(&mut self) {
        let bytes: Vec<u8> = self.0.iter().flat_map(|x| x.to_le_bytes()).collect();
        std::fs::write(std::env::var("TRACE").unwrap(), bytes).unwrap();
    }
}
thread_local! {
    static V9_TRACE: std::cell::RefCell<Words> = const { std::cell::RefCell::new(Words(Vec::new())) };
}
''')
