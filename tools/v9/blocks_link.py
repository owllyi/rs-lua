#!/usr/bin/env python3
"""Use via a gcc symlink at capture time, then run from the scratch directory."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys

if Path(sys.argv[0]).name == "gcc":
    args = sys.argv[1:]
    if "-o" in args and Path(args[args.index("-o")+1]).name.startswith("lua"):
        x = Path(os.environ["X"])
        saved = args.copy()
        for i, name in enumerate(args):
            if name.endswith(".o") and name.startswith("/tmp/"):
                saved[i] = str(x/Path(name).name)
                shutil.copy(name, saved[i])
        (x/"args").write_text(json.dumps(saved))
    os.execvp("cc", ["cc", *args])

args = json.loads(Path("args").read_text())
args = ["test.o" if "/lua.rs_lua-" in i else "libprotect.a"
        if "/librs_lua-" in i else i for i in args]
args[args.index("-o")+1] = sys.argv[1]
pad = int(sys.argv[2])
Path("place.ld").write_text("SECTIONS { .vm : ALIGN(4096) { . += %d; KEEP(*(.text.*12luaV_execute)) . = ALIGN(4096); } } INSERT BEFORE .text;" % pad)
subprocess.run(["cc", *args, "-Wl,--shuffle-sections=.text.*=7131", "-Wl,-T,place.ld"],check=True)
