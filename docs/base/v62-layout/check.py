"""Check normalized interpreter disassembly, ignoring relocation displacements."""
import csv, hashlib, re, subprocess, sys
from pathlib import Path

w = csv.writer(sys.stdout,lineterminator="\n")
w.writerow("host start size binary_sha256 normalized_sha256".split())
for mode in ("base","lazy","outline"):
    ref = None
    for pad in (0,16,32,48):
        host=Path(sys.argv[1]) / (mode+str(pad))
        symbols=subprocess.check_output(["nm","-S",host],text=True)
        line, = [l for l in symbols.splitlines() if l.endswith("12luaV_execute")]
        start,size = [int(x,16) for x in line.split()[:2]]
        assert start % 64 == pad
        code=subprocess.check_output(["objdump","-d","-Mintel","--no-show-raw-insn",
            "--start-address="+str(start),"--stop-address="+str(start+size),host], text=True)
        ops=[]
        for addr,body in re.findall(r"^\s*([a-f0-9]+):\s+(.+)$",code,re.M):
            body=body.split(" #")[0].strip()
            body=re.sub(r"\[rip[+-]0x[0-9a-f]+\]", "[rip+disp]",body)
            body=re.sub(r"\b[0-9a-f]+ <", "<",body)
            ops.append((int(addr,16)-start,body))
        assert len(ops)>1000
        if ref is None:
            ref=ops
        assert ref==ops, next(((x,y) for x,y in zip(ref,ops) if x!=y), "length")
        w.writerow([host.name,hex(start),size,hashlib.sha256(host.read_bytes()).hexdigest(),
                    hashlib.sha256(repr(ops).encode()).hexdigest()])
