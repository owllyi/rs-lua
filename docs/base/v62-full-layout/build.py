"""Reassemble the VM object for a fixed Rust 1.100.1 release build."""
from pathlib import Path
import subprocess,sys,re,itertools
root,work=map(Path,sys.argv[1:3])
src,=root.rglob("lua.rs_lua*.rcgu.s")
text=re.sub(r"(?m)^\s*\.prefalign\s+4,.*$", "\n\t.p2align 4",src.read_text())
assert ".prefalign" not in text
assert ".LBB519_188-.LJTI519_0" in text
args=(work/"args").read_text().splitlines()
for n,arg in enumerate(args):
    if arg.endswith(".o"):
        args[n]=str(work/("vm.o" if "lua.rs_lua" in arg else Path(arg).name))
    if arg.endswith(".rlib") and "librs_lua-" in arg:
        obj,=root.rglob("protect.o")
        args[n]=str(obj)
ld=work/"vm.ld"
ld.write_text("SECTIONS { .vmtest ALIGN(4096) : { . += 16; *(.text.*12luaV_execute) . = ALIGN(4096); } } INSERT BEFORE .text;")
layouts=itertools.product((0,16,32,48),(0,32))
if "sweep" in sys.argv[3:]:
    layouts=itertools.product((0,),range(0,64,8))
for x,t in layouts:
    s=text
    for first,after,pad in [(27,30,t),(188,192,x)]:
        for idx,size in ((first,pad),(after,64-pad)):
            label=f".LBB519_{idx}:"
            assert s.count(label)==1
            s=s.replace(label,f".space {size},0x90\n"+label if size else label)
    subprocess.run(["as","-o",work/"vm.o"],input=s.encode(),check=True)
    args[args.index("-o")+1]=str(work/f"x{x}t{t}")
    subprocess.run(["cc",*args,"-Wl,-T,"+str(ld)],check=True)
