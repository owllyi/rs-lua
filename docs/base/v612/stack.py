"""Filter the dynamic address differences produced by inspect_ops.py."""
import csv,re,sys
from pathlib import Path
root=Path(sys.argv[1])
w=csv.writer(sys.stdout,lineterminator='\n')
w.writerow(['build','op','function','count','address','instruction'])
for path in sorted(root.glob('*.asm')):
    host,op=re.fullmatch('([a-z]+|C)(SETFIELD|SETI|MOVE|GETFIELD)',path.stem).groups()
    for row in path.read_text().splitlines():
        fn,k,addr,asm=row.split(maxsplit=3)
        if '(%rsp)' in asm or asm.startswith('call'):
            w.writerow([host,op,fn,k,addr,asm.split(' <')[0].split(' #')[0].strip()])
