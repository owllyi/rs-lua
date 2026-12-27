"""Patch an unpacked, clean scratch tree to record complete dispatch streams."""
import sys
from pathlib import Path

root = Path(sys.argv[1]).resolve()
if root == Path(__file__).resolve().parents[2] or (root / '.git').exists():
    raise SystemExit('use disposable copy')
p = root/'src/core/lvm/runtime/execute.rs'
s = p.read_text()
key = '                let op = i.op();'
assert s.count(key) == 1 and 'V9_FLOW' not in s
s = s.replace('window.retire();','record(255); window.retire();')
s = s.replace(key, key + '''
                record(if events != 0 || pending { 254 } else { op });''')
# The extra marker only identifies comparisons with two numeric operands.
s = s.replace('protect!(ltm::luaV_equalobj(l, x, y))','''if number(x) && number(y) {record(253);}
                                protect!(ltm::luaV_equalobj(l, x, y))''')
s = s.replace('protect!(ltm::luaV_order(l, x, y, op == OP_LE))','''if number(x) && number(y) {record(253);}
                                protect!(ltm::luaV_order(l, x, y, op == OP_LE))''')
s = s.replace('protect!(ltm::luaV_order(\n','''if number(x) {record(253);}
                                protect!(ltm::luaV_order(
''')
p.write_text(s+'''
fn number(v:TValue)->bool {v.as_integer().is_some() || v.as_float().is_some()}
fn record(b:u8){V9_FLOW.with(|f|f.borrow_mut().0.push(b));}
struct Flow(Vec<u8>);
impl Drop for Flow {
    fn drop(&mut self) {std::fs::write(std::env::var("FLOW").unwrap(),&self.0).unwrap();}
}
thread_local! {
    static V9_FLOW: std::cell::RefCell<Flow> = const {std::cell::RefCell::new(Flow(Vec::new()))};
}
''')
s = p.read_text().replace('record(if events', 'let flow_start = pos(); record(if events')
for key in ['Call::Lua(active) => {','boundary::Tail::Reused(active) => {',
            '(ci, cl, p, code) = resume!(caller);']:
    assert s.count(key)==1
    s=s.replace(key,key+' tag_lua(flow_start);')
p.write_text(s+'''
fn pos()->usize {V9_FLOW.with(|f|f.borrow().0.len())}
fn tag_lua(start:usize){
    // Exclude transitions with intervening dispatch, e.g. a close metamethod.
    if pos()==start+2 {record(252);}
}
''')
