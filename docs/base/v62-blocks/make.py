"""Replay the recorded hot blocks only. No Lua input or runtime modifications."""
import sys, subprocess, re, itertools
from pathlib import Path

root=Path(__file__).resolve().parent
dst=Path(sys.argv[1]).resolve()
lines=(root.parent/"v62-loop/paths.txt").read_text().splitlines()
ops={}
for group,name,n in (("G","GETTABLE",48),("A","ADD",31),("F","FORLOOP",36),("D","FORLOOP",53)):
    start=lines.index("outline array "+name)+1
    for line in lines[start+(36 if group=="D" else 0):start+n]:
        addr,body=line.split(" ",1)
        ops[addr]=(group,body)
header="""
.intel_syntax noprefix
.section .note.GNU-stack,"",@progbits
.data
flag: .quad 0
ptr: .quad flag
.text
.balign 4096
.globl replay
replay:
push rbp
push rbx
push r12
push r13
push r14
push r15
sub rsp,320
mov [rsp+32],rdi
mov r13,rsi
lea r12,[rip+flag]
lea r8,[rip+flag-40]
xor r11d,r11d
lea rbp,[rip+tbl]
jmp Lb8a21
done:
add rsp,320
pop r15
pop r14
pop r13
pop r12
pop rbx
pop rbp
ret
fail: ud2
tbl:
"""
header+="".join(".long "+{12:"Lb8b28",34:"Lb9a9e",73:"Lbaac2"}.get(i,"fail")+"-tbl\n" for i in range(84))
# Keep table out of the first hot block.
header=header.replace("tbl:",".section .rodata\ntbl:")+"\n.text\n"
for bits in itertools.product("01",repeat=4):
    shifts={k:16+32*int(b) for k,b in zip("DFAG",bits)}
    shifts["G"]+=64 # leave room beyond indirect jump
    src=header
    for addr,(g,body) in sorted(ops.items()):
        if "sub" in sys.argv[2:]:
            key = (0 if addr<"bcfe7" else 1 if addr<"bd053" else 2) if g=="A" else 3 if g=="D" and addr>="b8b00" else None
            off=int(addr,16)-0xb88b0+16+64*(g=="G")+(32*int(bits[key]) if key is not None else 0)
        else:
            off=int(addr,16)-0xb88b0+shifts[g]
        body=body.replace("[rip+0x55e47]","[rip+ptr]")
        if body.startswith("j") and not body.endswith("rcx"):
            op,target=body.split()
            label="L"+target if target in ops else {"bcc75":"done","bcff8":"shortA","badee":"shortG","bade9":"shortG"}.get(target,"fail")
            body=op+" "+label
        src+=f".org replay+{off},0x90\nL{addr}: {body}\n"
        if addr=="bcff6": src+="shortA: ud2\n"
        if addr=="bade4": src+="shortG: ud2\n"
    path=dst/("b"+"".join(bits))
    path.with_suffix(".s").write_text(src)
    subprocess.run(["cc","-O2","-no-pie",root/"driver.c",path.with_suffix(".s"),"-o",path],check=True)
