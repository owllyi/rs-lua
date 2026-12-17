"""Compare x86-64 dispatch symbols with process-wide Cachegrind branch counts."""
import csv
from pathlib import Path
import re
import subprocess
import sys


def inspect(binary, cg):
    functions = {'luaV_execute', 'rs_lua::core::lvm::runtime::dispatch'}
    lines = subprocess.check_output(['nm', '-SC', binary], text=True).splitlines()
    [(addr, size, _, name)] = [r for line in lines
        if len(r := line.split(maxsplit=3)) == 4 and r[-1] in functions]
    start, length = int(addr, 16), int(size, 16)
    dump = subprocess.check_output(['objdump', '-d', '--no-show-raw-insn',
        f'--start-address={start}', f'--stop-address={start+length}', binary], text=True)
    ops = [s.strip() for s in dump.splitlines() if re.match(r'^\s*[\da-f]+:\s', s)]
    branches = sum(bool(re.search(r'\s+j(?!mp)\w+\s', s)) for s in ops)
    indirect = sum(bool(re.search(r'\s+jmp\s+\*', s)) for s in ops)
    stack = sum('(%rsp' in s for s in ops)
    calls = sum(bool(re.search(r'\s+call\s', s)) for s in ops)
    profile = Path(cg).read_text().splitlines()
    if 'events: Ir Bc Bcm Bi Bim' not in profile:
        raise ValueError('Expected Cachegrind --branch-sim=yes without cache simulation')
    totals = next(s.split()[1:] for s in profile if s.startswith('summary:'))
    return [name, length, len(ops), branches, indirect, stack, calls, *totals]


if __name__ == '__main__':
    writer = csv.writer(sys.stdout, lineterminator='\n')
    writer.writerow('build symbol bytes ops jcc indirect_jumps rsp_operands calls Ir Bc Bcm Bi Bim'.split())
    for label, binary, cg in zip(*[iter(sys.argv[1:])]*3, strict=True):
        writer.writerow([label, *inspect(binary, cg)])
