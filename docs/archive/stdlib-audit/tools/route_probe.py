"""Apply only to an isolated untracked git archive of main. No editing live checkouts."""
from pathlib import Path
import sys,hashlib
root=Path(sys.argv[1]).resolve()
assert root.name=='lab' and not (root/'.git').exists()
mode=sys.argv[2]
assert mode in ('switch','static')
path=root/'src/libs/lbaselib.rs'
names=['IPairsAux','Next','IPairs','Type','RawEqual','RawGet','RawLen','RawSet','Select']
orig=path.read_text()
assert 'ROUTE_TEST' not in orig
path.write_text(orig+'''
// ROUTE_TEST: keep the original public wrappers, frames and evaluate functions.
#[cfg(all(feature="rust-api", feature="c-api"))]
pub(super) const PROBES: &[super::builtin::Entry] = &[
'''+''.join(f'    ({name}, |l| unsafe {{ evaluate(l, Op::{name}) }}),\n' for name in names)+'];\n')
path=root/'src/libs/builtin.rs'
s=path.read_text().replace('use super::{lmathlib,','use super::{lbaselib, lmathlib,').replace('+ ltablib::COUNT;', '+ ltablib::COUNT + lbaselib::PROBES.len();')
# The selector runs once in the existing OnceLock, outside timed loops.
select='let extra = lbaselib::PROBES;'
if mode=='switch':
    select='''let extra = match std::env::var("RS_LUA_AUDIT").as_deref() {
            Ok("off") => &lbaselib::PROBES[..0],
            Ok("iter") => &lbaselib::PROBES[..3],
            Ok("type") => &lbaselib::PROBES[3..4],
            Ok("raw") => &lbaselib::PROBES[4..],
            _ => lbaselib::PROBES,
        };'''
s=s.replace('let entries = lmathlib::BODIES',select+'\n        let entries = lmathlib::BODIES').replace('.chain(&table);','.chain(&table)\n            .chain(extra);')
assert s.count('.chain(extra)')==1
path.write_text(s)
