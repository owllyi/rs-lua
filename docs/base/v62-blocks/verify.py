"""Validate addresses, normalized operands, direct hot edges and fallthrough."""
from pathlib import Path
import sys, subprocess, re, itertools

lines=(Path(__file__).parent.parent/"v62-loop/paths.txt").read_text().splitlines()
for bits in itertools.product("01",repeat=4):
    host=Path(sys.argv[1])/("b"+"".join(bits))
    asm=subprocess.check_output(["objdump","-d","-w","-Mintel",host],text=True)
    base=int(re.search(r"(\w+) <replay>:",asm)[1],16)
    assert base==0x403000
    ins={}
    for address,raw,body in re.findall(r"^\s*([0-9a-f]+):\t([^\t\n]+)\t(.+)$",asm,re.M):
        ins[int(address,16)]=(len(raw.split())," ".join(body.split()))
    for group,name,n in (("G","GETTABLE",65),("A","ADD",48),("F","FORLOOP",53)):
        start=lines.index("outline array "+name)+1
        seq=lines[start:start+n]
        def loc(i):
            g=group if i<n-17 else "D"
            if "sub" in sys.argv[2:]:
                key = (0 if i<20 else 1 if i<25 else 2) if g=="A" else 3 if g=="D" and i>=n-12 else None
                shift=16+64*(g=="G")+(32*int(bits[key]) if key is not None else 0)
            else:
                shift=16+32*int(bits["DFAG".index(g)])+64*(g=="G")
            return base+int(seq[i].split()[0],16)-0xb88b0+shift
        for i,line in enumerate(seq):
            _,op,args=line.split(" ",2)
            at=loc(i)
            size,actual=ins[at]
            if op.startswith("j") and args!="rcx":
                a,dest,*_=actual.split()
                assert a==op
                taken=args==seq[(i+1)%n].split()[0]
                assert (int(dest,16) if taken else at+size)==loc(i+1)
            else:
                if "rip" in args:
                    assert actual.startswith("mov r12,QWORD PTR [rip+") and "<ptr>" in actual
                else:
                    assert actual==op+" "+args,(line,actual)
                if i+1<n:
                    assert at+size==loc(i+1),(line,actual,loc(i+1)-at,size)
print("16 layouts checked")
