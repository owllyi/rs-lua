"""P0 diagnostics on disposable source copies only. E changes a hidden Rust type."""
from pathlib import Path
import re
import sys

root=Path(sys.argv[1]).resolve()
mode=sys.argv[2]
if root==Path(__file__).resolve().parents[2] or (root/'.git').exists() or mode not in ('E','W','EW','T','TE','WT','WTE'):
    raise SystemExit('use fresh unpacked source and E, W, EW, T, TE, WT or WTE')
p=root/'src/core/lvm/runtime/execute.rs'
s=p.read_text()
if 'E' in mode:
    # The CLI is the only writer. Every byte read is interpreted as nonzero/zero.
    lib=root/'src/lib.rs'
    cli=root/'src/cli/lua.rs'
    lib.write_text(lib.read_text().replace('CLI_INTERRUPT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false)',
                                        'CLI_INTERRUPT: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0)'))
    cli.write_text(cli.read_text().replace('CLI_INTERRUPT.store(true,','CLI_INTERRUPT.store(1,')
                                   .replace('CLI_INTERRUPT.store(false,','CLI_INTERRUPT.store(0,'))
    s=s.replace('CLI_INTERRUPT.swap(false, Relaxed)', 'CLI_INTERRUPT.swap(0, Relaxed) != 0')
    s=s.replace('if events | (pending as u8) != 0 {','if events | pending != 0 {\n                    let pending = pending != 0;')
if 'W' in mode:
    defs=(root/'src/defs/lopcodes.rs').read_text()
    opcodes=dict(re.findall(r'const (OP_\w+): u8 = (\d+);',defs))
    # Only widen the outer match discriminator. Keep existing operand methods.
    head,body=s.split('                match op {\n',1)
    def arm(m):
        return re.sub(r'OP_\w+',lambda x:opcodes[x[0]],m[0])
    body=re.sub(r'^                    OP_[A-Z0-9_.= |]+ =>',arm,body,flags=re.M)
    s=head+'                match i.0 & 127 {\n'+body
p.write_text(s)
if 'T' in mode:
    # Cover the upper bound of the 7-bit field with a guarded error path.
    # No invalid opcode may enter the VARARGPREP body.
    prep="83" if 'W' in mode else 'OP_VARARGPREP'
    assert s.count('                    '+prep+' => {') == 1
    s=s.replace('                    '+prep+' => {','                    '+prep+""" | 127 => {
                        if !valid_prep(op) {
                            save!();
                            return Err(LUA_ERRRUN);
                        }""")
    s+='''
#[inline(never)]
fn valid_prep(op:u8)->bool { op == OP_VARARGPREP }
'''
    p.write_text(s)
