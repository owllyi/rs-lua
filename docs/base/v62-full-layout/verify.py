"""Check that the recorded hot paths moved only by the prescribed deltas."""
from pathlib import Path
import csv,re

root=Path(__file__).parent
import sys
if "sweep" in sys.argv[1:]: root=root/"sweep"
lines=(root/"paths.txt").read_text().splitlines()
paths={}
for r in csv.DictReader((root/"trace.csv").open()):
    h,c,p=r["host"],r["case"],r["path"]
    x,t=map(int,re.fullmatch(r"x(\d+)t(\d+)",h).groups())
    assert lines.pop(0)==f"{h} {c} {p}"
    n=int(r["ir"])
    assert n=={"GETTABLE":65,"ADD":48,"FORLOOP":53}[p]
    seq=[]
    for i in range(n):
        pc,op,args=lines.pop(0).split(" ",2)
        delta=x if p=="ADD" and i<20 else t if i>=n-12 else 0
        target="branch" if op.startswith("j") and re.fullmatch("[a-f0-9]+",args) else args
        seq.append((int(pc,16)-delta,op,target))
    assert paths.setdefault((c,p),seq)==seq,(h,c,p)
assert not lines and len(paths)==5
print("X",hex(paths["sum","ADD"][0][0]),"T",hex(paths["sum","ADD"][-12][0]))
