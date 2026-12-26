"""Transform an exported copy only. Input is the original execute.rs on stdin."""
import sys

a, b = sys.argv[1]
s = sys.stdin.read()
if a == '1':
    # An installed frame roots its closure and immutable prototype. The
    # existing resume/leave paths still update the outer frame tuple.
    marker = '                // The storage classification'
    assert s.count(marker) == 1
    before, body = s.split(marker)
    body = body.replace('(*p)', '(*current)').replace('&*p,', '&*current,')
    body = body.replace('adjust_varargs(l, ci, p)', 'adjust_varargs(l, ci, current)')
    s = before + '''                let current = (*cl).prototype;
                let slots = usize::from((*current).slots);
''' + marker + body
if b == '1':
    start = s.index('                    OP_ADDI =>')
    stop = s.index('                    OP_MMBIN..=', start)
    arms = s[start:stop]
    assert arms.count('=> arith!') == 25
    s = s[:start] + s[stop:]
    pos = s.index('                match op {\n                    OP_MOVE')
    s = s[:pos] + '''                if (OP_ADDI..=OP_SHR).contains(&op) {
                    match op {
''' + arms + '''                        _ => return Err(LUA_ERRRUN),
                    }
                    continue;
                }
''' + s[pos:]
sys.stdout.write(s)
