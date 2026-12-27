"""Apply only to a clean disposable V9.1b export. No public build switch."""
import sys
from pathlib import Path

root = Path(sys.argv[1]).resolve()
if root == Path(__file__).resolve().parents[2] or (root/'.git').exists():
    raise SystemExit("use unpacked source")
p = root/'src/core/lvm/runtime/execute.rs'
s = p.read_text()
key = '                let op = i.op();'
assert s.count(key)==1 and 'V9_NEXT' not in s
s = s.replace(key, '''
                // Only immutable validated programs, no hook or pending event.
                let i = if events == 0 && matches!(i.op(), OP_MOVE | OP_LOADI |
                        OP_LOADF | OP_LOADTRUE | OP_LOADFALSE | OP_ADDI | OP_ADD) {
                    match V9_NEXT[i.op() as usize](&window, &mut code, &(*p).code, i, 32) {
                        Some(issued) => issued,
                        None => continue,
                    }
                } else { i };
''' + key)
p.write_text(s + '''
type Next = for<'a> unsafe fn(&Window, &mut Code<'a>, &'a [Instruction], Instruction, u8)
    -> Option<Instruction>;
static V9_NEXT: [Next;128] = {
    let mut t = [leaf::<255> as Next;128];
    macro_rules! add { ($op:ident) => { t[$op as usize] = leaf::<$op>; } }
    add!(OP_MOVE); add!(OP_LOADI); add!(OP_LOADF); add!(OP_LOADTRUE);
    add!(OP_LOADFALSE); add!(OP_ADDI); add!(OP_ADD);
    t
};

// SAFETY: caller issued i exactly once for this validated frame. Only pure
// non-allocating operations are permitted. No reference survives a boundary.
// An unhandled word returns already issued. None means poll again before fetch.
#[inline(never)]
unsafe fn leaf<'a,const O:u8>(w:&Window, pc:&mut Code<'a>, words:&'a [Instruction],
                             i:Instruction, left:u8) -> Option<Instruction> {
    unsafe {
        let v = match O {
            OP_MOVE => (*w.register(i.b())).get(),
            OP_LOADI => TValue::integer(i.sbx()),
            OP_LOADF => TValue::float(i.sbx() as f64),
            OP_LOADTRUE | OP_LOADFALSE => TValue::boolean(O==OP_LOADTRUE),
            OP_ADDI | OP_ADD => {
                let Some(a) = (*w.register(i.b())).get().as_integer() else {return Some(i)};
                let b = if O==OP_ADD {
                    let Some(b)=(*w.register(i.c())).get().as_integer() else {return Some(i)};
                    b
                } else { i.c() as i64 - 127 };
                // Validated successful arithmetic skips its MMBIN companion.
                pc.transfer(words,1);
                TValue::integer(a.wrapping_add(b))
            }
            _ => return Some(i),
        };
        (*w.register(i.a())).set(v);
        if left <= 1 || crate::CLI_INTERRUPT.load(Relaxed) {return None}
        // No supported word is terminal. The final return exits to the VM.
        let next = pc.fetch_present(words);
        V9_NEXT[next.op() as usize](w,pc,words,next,left-1)
    }
}
''')
if '--scalar' in sys.argv:
    # All instruction words fit in u32. A separate high bit signals re-poll.
    s = p.read_text().replace('''Some(issued) => issued,
                        None => continue,''','''value if value <= u32::MAX as u64 => Instruction(value as u32),
                        _ => continue,''')
    head, leaf = s.split("type Next = for<'a>")
    leaf = leaf.replace('Option<Instruction>', 'u64').replace('return Some(i)', 'return u64::from(i.0)').replace('return None', 'return 1u64 << 32')
    p.write_text(head+"type Next = for<'a>"+leaf)
