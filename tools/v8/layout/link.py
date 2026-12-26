#!/usr/bin/env python3
"""Re-link identical object inputs; do not rebuild for each position."""
import os,sys,subprocess as sp
from pathlib import Path
args=sys.argv[1:]
i=args.index('-o')+1
if Path(args[i]).name.split('-')[0]=='lua':
    root=Path(os.environ['D'])
    prefix=os.environ['CELL']
    for pad in ('orig',0,16,32,48,64,128,160,192,4096,3936):
        a=args.copy()
        a[i]=str(root/f'{prefix}-{pad}')
        a+=['-Wl,--shuffle-sections=.text.*=7131']
        if pad!='orig':
            script=root/f'{pad}.ld'
            script.write_text('SECTIONS { .spacing : { . = ALIGN(16); . += %d; } } INSERT BEFORE .text;\n'%pad)
            a.append('-Wl,-T,'+str(script))
        sp.run(['cc',*a],check=True)
os.execvp('cc',['cc',*args])
