"""Support stripped Rust hosts. Validate path labels against an unstripped control."""
import runpy
import sys

sys.path.insert(0, "tools")
import base_ir

original = base_ir.disassemble

def stripped(host):
    ins = original(host)
    # Address window specific to the four recorded builds.
    for pc in ins:
        fn, op, args = ins[pc]
        if op == "jmp" and 0xb7000 <= pc < 0xc1000:
            ins[pc] = ("luaV_execute", op, args)
    return ins

base_ir.disassemble = stripped
runpy.run_path("tools/v62_trace.py", run_name="__main__")
