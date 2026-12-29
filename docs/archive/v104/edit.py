import sys
from pathlib import Path
v=sys.argv[1]
def edit(f,a,b):
 p=Path('src/'+f+'.rs')
 s=p.read_text()
 assert s.count(a)==1
 p.write_text(s.replace(a,b))
if 'i' in v:
 edit('libs/lbaselib','evaluate(l, Op::IPairsAux)','ipairsaux(l)')
 edit('libs/lbaselib','evaluate(l, Op::Next)','next(&mut *l)')
if 'a' in v:
 edit('libs/lbaselib','    let index = TValue::integer(integer(s, 2)?.wrapping_add(1));','''    // A present array element cannot invoke __index. Leave holes, hash
    // keys, conversions and errors to the ordinary VM lookup.
    if let Some(i) = s.stack_value(2).and_then(TValue::as_integer)
        && let Some(t) = s.stack_value(1).and_then(TValue::table)
        && let Some(v) = unsafe { (*t).array_value(i.wrapping_add(1)) }
        && v.tt != LUA_TNIL
    {
        s.push(TValue::integer(i.wrapping_add(1)));
        s.push(v);
        return Ok(2);
    }
    let index = TValue::integer(integer(s, 2)?.wrapping_add(1));''')
if 'n' in v:
 edit('core/lobject','''                return Some(snprintf(ptr, 64, c"%lld".as_ptr(), self.value.i) as usize);''','''                // Decimal integers need at most 19 digits and one sign.
                // Keep the trailing NUL for C-facing callers.
                let i = self.value.i;
                let mut n = i.unsigned_abs();
                let sign = usize::from(i < 0);
                let len = sign + n.checked_ilog10().map_or(1, |k| k as usize + 1);
                buf[0] = b'-';
                buf[len] = 0;
                for byte in buf[sign..len].iter_mut().rev() {
                    *byte = b'0' + (n % 10) as u8;
                    n /= 10;
                }
                return Some(len);''')
if 's' in v:
 edit('core/ltm','''                let mut len = (*l).slot(top - 1).string_view().ok_or(LUA_ERRRUN)?.len();''','''                // Two strings can be copied directly from their rooted
                // operands. Finish both copies before interning may run GC.
                if total == 2
                    && let Some(left) = x.string_view()
                    && let Some(right) = (*l).slot(top - 1).string_view()
                    && left.len() <= super::lstring::MAXSHORTLEN
                    && right.len() <= super::lstring::MAXSHORTLEN - left.len()
                {
                    let mut buf = [0; super::lstring::MAXSHORTLEN];
                    let len = left.len() + right.len();
                    buf[..left.len()].copy_from_slice(left.as_bytes());
                    buf[left.len()..len].copy_from_slice(right.as_bytes());
                    let joined = (*l).api_string(&buf[..len]).ok_or(LUA_ERRMEM)?;
                    (*l).put(floor, joined);
                    (*l).set_top(floor + 1);
                    return Ok(());
                }
                let mut len = (*l).slot(top - 1).string_view().ok_or(LUA_ERRRUN)?.len();''')
if 'd' in v:
 edit('core/lobject','''                return Some(snprintf(ptr, 64, c"%lld".as_ptr(), self.value.i) as usize);''','''                // Fill backwards so even i64::MIN needs no digit count
                // or signed negation. Keep a trailing NUL for C callers.
                let i = self.value.i;
                let mut n = i.unsigned_abs();
                let mut digits = [0u8; 20];
                let mut start = digits.len();
                loop {
                    start -= 1;
                    digits[start] = b'0' + (n % 10) as u8;
                    n /= 10;
                    if n == 0 {
                        break;
                    }
                }
                if i < 0 {
                    start -= 1;
                    digits[start] = b'-';
                }
                let len = digits.len() - start;
                buf[..len].copy_from_slice(&digits[start..]);
                buf[len] = 0;
                return Some(len);''')
