"""Run once in a clean git archive of 79da01f, never in the worktree."""
from pathlib import Path
if Path('.git').exists():
    raise SystemExit("use isolated archive")
p=Path('src/core/lvm/runtime/execute.rs')
lines=p.read_text().splitlines(True)
assert len(lines[147]) and 'let op = i.op();' in lines[147]
for n,line in enumerate(lines,1):
    before={100:'eprintln!("F {:p} {:p}",l,ci);',195:'eprintln!("P");',
            256:'eprintln!("M");',275:'eprintln!("X");',346:'eprintln!("X");',
            485:'eprintln!("J");',597:'eprintln!("T");',611:'eprintln!("T");',632:'eprintln!("X");'}
    if n in before:
        line=before[n]+line
    if 'window.retire();' in line:
        line='eprintln!("R");'+line
    if 'window = Window::restore' in line:
        line='eprintln!("W");'+line
    if n==148:
        line+='eprintln!("O {} {}",op,events);\n'
    if n==341:
        line=line.replace('if !ltm::probe_set(l, object, key, value) {','let hit=ltm::probe_set(l, object, key, value); eprintln!("S {}",hit as u8); if !hit {')
    if n==453:
        line='if x.tt & 15 == 3 && y.tt & 15 == 3 { eprintln!("N"); }'+line
    if 'protect!(ltm::luaV_order(' in line and n!=453:
        line='if x.tt & 15 == 3 { eprintln!("N"); }'+line
    if n==204:
        line='eprintln!("B");'+line
    lines[n-1]=line
p.write_text(''.join(lines))
