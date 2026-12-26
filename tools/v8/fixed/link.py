#!/usr/bin/env python3
"""Retain default link, map and LLD inputs for repeatable layout control."""
import os,sys
from pathlib import Path
args=sys.argv[1:]
if Path(args[args.index('-o')+1]).name.split('-')[0]=='lua':
    dst=Path(os.environ['D'])/os.environ['CELL']
    args+=['-Wl,-Map='+str(dst)+'.map','-Wl,--reproduce='+str(dst)+'.tar']
os.execvp('cc',['cc',*args])
