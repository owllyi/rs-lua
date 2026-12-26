#!/usr/bin/env python3
"""Link the same final CLI objects three ways before rustc releases them."""
import os
from pathlib import Path
import subprocess
import sys

args = sys.argv[1:]
out = args.index('-o') + 1
if Path(args[out]).name.split('-')[0] == 'lua':
    for seed in ['7131', '7132']:
        alt = args.copy()
        alt[out] = os.environ['P13_OUT'] + '-' + seed
        subprocess.run(['cc', *alt, '-Wl,--shuffle-sections=.text.*='+seed], check=True)
os.execvp('cc', ['cc', *args])
