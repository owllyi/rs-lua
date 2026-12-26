"""Check actual text addresses in all six linked ELF files."""
from collections import defaultdict
from pathlib import Path
import os
import subprocess

root = Path(os.environ['D'])
vm = '::luaV_execute'
hot = [vm, '::write_slot', '::resolve_other', '::poscall', '::new_string::<true>',
       '::lbaselib::evaluate', 'rs_base_type', 'rs_invoke_c', 'rs_wrap_base_type']
tables = []
for phase in (0, 32):
    for host in ('base', 'cache', 'pre'):
        path = root / f'{host}-{phase}'
        symbols = defaultdict(list)
        for row in subprocess.check_output(['nm','-SC',path], text=True).splitlines():
            fields = row.split(maxsplit=3)
            if len(fields) == 4 and fields[2] in ('t','T'):
                addr, size, _, name = fields
                symbols[name].append((int(addr,16), int(size,16)))
        for suffix in hot:
            (addr, size), = [s for n in symbols if n.endswith(suffix) for s in symbols[n]]
            if suffix == vm and (addr != 0x50000+phase or size != 0x68cf):
                raise ValueError((path,suffix,addr,size))
        tables.append(symbols)
common = set.intersection(*(set(t) for t in tables))
changed = [n for n in common if not n.endswith(vm) and
           len({tuple(a for a,_ in t[n]) for t in tables}) != 1]
print(len(common), 'common text names including VM, other address differences', len(changed))
for suffix in hot:
    name, = [n for n in common if n.endswith(suffix)]
    print(suffix, *(hex(t[name][0][0]) for t in tables))
    if name in changed:
        raise ValueError(name)
for name in sorted(changed)[:5]:
    print(name[:100])
if changed or len(common) < 1700:
    raise ValueError("unexpected fixed layout")
if os.environ.get('PIN_TABLE') == '1':
    import hashlib
    for phase in (0, 32):
        blobs = []
        for host in ('base','cache','pre'):
            path = root / f'{host}-{phase}'
            row, = [r for r in subprocess.check_output(['readelf','-SW',path],text=True).splitlines()
                    if ' .dispatch ' in r]
            addr, offset, length = [int(field,16) for field in row.split()[3:6]]
            if (addr,length) != (0x1e000,0x17c):
                raise ValueError(row)
            data = path.read_bytes()
            blobs.append(data[offset:offset+length])
            print(path.name,hashlib.sha256(data).hexdigest())
        if len(set(blobs)) != 1:
            raise ValueError('different dispatch tables')
