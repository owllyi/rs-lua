#!/usr/bin/env python3
"""Move only the interpreter section within a fixed-size executable region."""
from pathlib import Path
import sys,os,subprocess as sp
args=sys.argv[1:]
i=args.index('-o')+1
if Path(args[i]).name.split('-')[0]=='lua':
    root=Path(os.environ['D'])
    for n in ([0,16,32,48] if os.environ.get("V8_FOUR_PHASES")=="1" else [0,16,32,48,64,80,96,112,928,1088]):
        script=root/f'vm{n}.ld'
        script.write_text('SECTIONS { .vm : ALIGN(4096) { . += %d; KEEP(*(.text.*12luaV_execute)) . = ALIGN(4096); } } INSERT BEFORE .text;'%n)
        a=args.copy()
        a[i]=str(root/f'vm{n}')
        sp.run(['cc',*a,'-Wl,--shuffle-sections=.text.*=7131','-Wl,-T,'+str(script)],check=True)
os.execvp('cc',['cc',*args])
