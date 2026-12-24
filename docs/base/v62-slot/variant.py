"""Apply only to a disposable source copy. Keep integer checks and jump policy."""
import sys,subprocess
from pathlib import Path

dst=Path(sys.argv[1]).resolve()
mode=sys.argv[2]
if mode not in ("index","window","inlined","compact"):
    raise ValueError(mode)
subprocess.run([sys.executable,Path(__file__).parent.parent/"v62-loop/variant.py",dst,"lazy"],check=True)
root=dst/"src/core/lvm/runtime"
vm=root/"execute.rs"
s=vm.read_text()
start=s.index("                        } else if let Some(next) =\n                            control!(numeric::float_loop")
end=s.index("                            jump!",start)
args="read!(a), step, &mut *reg!(a + 2)" if mode=="index" else "&mut *reg!(a).cast::<[StackValue; 3]>()"
s=s[:start]+"""                        // SAFETY: FORLOOP validation proves a..=a+2 is initialized.
                        // Exclusive borrow ends before any error handling or transfer.
                        // The helper cannot allocate, call Lua or move the stack.
                        } else if control!(numeric::float_loop("""+args+""")) {
"""+s[end:]
if mode=="compact":
    s=s.replace("numeric::float_loop("+args+")","numeric::float_loop("+args+").ok_or(numeric::ForError::InvalidControl)")
vm.write_text(s)
numeric=root/"numeric.rs"
s=numeric.read_text().replace("use crate::defs::lobject::TValue;","use crate::defs::lobject::{StackValue,TValue};")
s=s[:s.index("pub(super) fn float_loop(")]
s+="#[inline(always)]\n" if mode=="inlined" else "#[inline(never)]\n"
if mode=="index":
    s+="""pub(super) fn float_loop(counter: TValue, step: TValue, index: &mut StackValue) -> Result<bool, ForError> {
"""
else:
    s+="""pub(super) fn float_loop(slots: &mut [StackValue; 3]) -> Result<bool, ForError> {
    let [limit, delta, index] = slots;
    let counter = limit.get();
    let step = delta.get();
"""
s+="""    let stop = counter.as_float().ok_or(ForError::InvalidControl)?;
    let d = step.as_float().ok_or(ForError::InvalidControl)?;
    let x = index.get().as_float().ok_or(ForError::InvalidControl)? + d;
    let more = if d > 0.0 { x <= stop } else { stop <= x };
    if more { index.set(TValue::float(x)); }
    Ok(more)
}
"""
if mode=="compact":
    start=s.index("pub(super) fn float_loop(")
    s=s[:start]+s[start:].replace("Result<bool, ForError>","Option<bool>").replace(".ok_or(ForError::InvalidControl)?","?").replace("Ok(more)","Some(more)")
numeric.write_text(s)
