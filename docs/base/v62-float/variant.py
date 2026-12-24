"""Generate scalar or inlined float helpers on top of the lazy experiment."""
import subprocess,sys
from pathlib import Path

dst=Path(sys.argv[1]).resolve()
mode=sys.argv[2]
if mode not in ("scalar","forced"):
    raise ValueError(mode)
subprocess.run([sys.executable,Path(__file__).parent.parent/"v62-loop/variant.py",dst,"lazy"],check=True)
path=dst/"src/core/lvm/runtime/numeric.rs"
s=path.read_text()
start=s.index("pub(super) fn float_loop(")
s=s[:start]+"#[inline(always)]\n"+s[start:]
if mode=="scalar":
    a=s.index("    let x = index.as_float()",start)
    b=s.index("\n}",a)
    s=s[:a]+"""    let x = index.as_float().ok_or(ForError::InvalidControl)?;
    Ok(next_float(stop, d, x).map(TValue::float))
}

#[inline(never)]
fn next_float(stop: f64, d: f64, index: f64) -> Option<f64> {
    let x = index + d;
    let more = if d > 0.0 { x <= stop } else { stop <= x };
    more.then_some(x)"""+s[b:]
path.write_text(s)
