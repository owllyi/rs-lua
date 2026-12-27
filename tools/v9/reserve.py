"""Linux research only. Apply once to an unpacked disposable source copy."""
import sys
from pathlib import Path

root = Path(sys.argv[1]).resolve()
if root == Path(__file__).resolve().parents[2] or (root / '.git').exists():
    raise SystemExit('Use a disposable copy')
def patch(file, old, new):
    path = root / 'src/core' / file
    text = path.read_text()
    if text.count(old) != 1:
        raise ValueError(old)
    path.write_text(text.replace(old, new))

patch('lstate.rs', 'pub(super) allowhook: u8,', '''pub(super) allowhook: u8,
    pub(super) policy: u8,
    pub(super) wait_frames: u8,''')
patch('lstate.rs', 'nci: 0,', '''nci: 0,
                policy: *V9.get_or_init(|| std::env::var("V9").ok()
                    .and_then(|s| s.parse().ok()).unwrap_or(0)),
                wait_frames: 64,''')
with (root / 'src/core/lstate.rs').open('a') as out:
    out.write('\nstatic V9: std::sync::OnceLock<u8> = std::sync::OnceLock::new();\n')
patch('lvm/runtime/execute.rs', "        'frame: loop {", """        'frame: loop {
            if (*l).policy != 0 {
                if (*l).policy == 3 && (*l).wait_frames != 0 {
                    (*l).wait_frames -= 1;
                } else {
                    let start = (*l).stack.ptr;
                    let base = (*ci).func.ptr.offset_from_unsigned(start) + 1;
                    let cap = (*l).stack_last.ptr.offset_from_unsigned(start);
                    let eligible = (*l).policy != 4 || (*(*l).global).mainthread == l || cap >= 64;
                    if eligible && base + 256 > cap && base <= 4096 {
                        let g = (*l).global;
                        let size = if base <= 8 {264} else {base + 512};
                        let _ = ldo::luaD_reallocstack(l, (*g).alloc, &(*g).gcstopem, size);
                    }
                }
            }""")
patch('ldo.rs', 'if used <= LUAI_MAXSTACK && capacity > (used * 3).min(LUAI_MAXSTACK) {',
'''let floor = if (*l).policy >= 2 && ((*l).policy != 4 || (*(*l).global).mainthread == l) && capacity >= 264 { 264 } else { 0 };
        if capacity > floor && used <= LUAI_MAXSTACK && capacity > (used * 3).min(LUAI_MAXSTACK) {''')
patch('ldo.rs', '(used * 2).min(LUAI_MAXSTACK)', '(used * 2).max(floor).min(LUAI_MAXSTACK)')
