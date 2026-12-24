#!/usr/bin/env python3
"""Relink one Cargo bin target, inserting unused aligned text before user objects."""
import os,sys,subprocess,shutil,tempfile
from pathlib import Path
args=sys.argv[1:]
out=Path(args[args.index('-o')+1])
dest=Path(os.environ['LAYOUT_DIR'])
prefix=os.environ['LAYOUT_BUILD']
def link(objects,n):
    subprocess.run(['cc',*objects,*args],check=True)
    shutil.copy2(out,dest/f'{prefix}-{n}')
with tempfile.TemporaryDirectory() as tmp:
    obj=Path(tmp)/'pad.o'
    for n in map(int,os.environ['LAYOUT_PADS'].split(',')):
        subprocess.run(['cc','-c','-x','assembler','-','-o',obj],check=True,
            input=f'.section .text.pad,"ax",@progbits\n.globl layout_pad\nlayout_pad:\n.space {n},0x90\n.section .note.GNU-stack,"",@progbits\n',text=True)
        link(['-Wl,-u,layout_pad',obj],n)
    link([],0)
