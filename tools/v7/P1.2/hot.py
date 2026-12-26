"""List hot self-cost instructions from Callgrind --dump-instr=yes, ELF x86-64."""
from collections import Counter
from pathlib import Path
import re
import subprocess
import sys


def profile(path):
    lines = Path(path).read_text().splitlines()
    fn = next(re.search(r'fn=(\(\d+\)) .*luaV_execute$', x)[1]
              for x in lines if re.search(r'fn=(\(\d+\)) .*luaV_execute$', x))
    active = skip = False
    costs = Counter()
    addr = 0
    for line in lines:
        if line.startswith('fn='):
            active = line.split()[0] == 'fn='+fn
        if line.startswith('calls='):
            skip = True
        if not re.match(r'^(0x|[+*-])',line):
            continue
        pos, _, ir, *_ = line.split()
        if pos.startswith('0x'):
            addr = int(pos,16)
        elif pos != '*':
            addr += int(pos)
        if active and not skip:
            costs[addr] += int(ir)
        skip = False
    return costs


if __name__ == '__main__':
    host, exe, case = sys.argv[1:]
    asm = subprocess.check_output(['objdump','-d','--no-show-raw-insn',exe],text=True)
    ops = {int(m[1],16):m[2] for m in re.finditer(r'^\s*([\da-f]+):\s+(.+)$',asm,re.M)}
    delta = profile(f'{case}-{host}-20000.cg') - profile(f'{case}-{host}-10000.cg')
    for addr, count in sorted(delta.items()):
        if count >= 5000:
            print(hex(addr), count, ops[addr].split('#')[0].strip())
