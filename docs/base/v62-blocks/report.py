from pathlib import Path
import csv,sys,itertools
from statistics import median

sub="sub" in sys.argv[1:]
keyname="XYZT" if sub else "DFAG"
rows=list(csv.DictReader((Path(__file__).parent/("sub" if sub else ".")/"time.csv").open()))
t={(r["case"],r["cpu"],int(r["round"]),r[keyname]):float(r["ms"]) for r in rows}
assert len(t)==len(rows)==768
w=csv.writer(sys.stdout,lineterminator="\n")
w.writerow("case factor cpu ratio wins pairs min_context max_context".split())
for case in ("sum","array"):
    for j,g in enumerate(keyname+"*"):
        for cpu in ("2","3","all"):
            by=[]
            for bits in itertools.product("01",repeat=3 if g!="*" else 0):
                def key(b):
                    return "".join(bits[:j])+b+"".join(bits[j:]) if g!="*" else b*4
                by.append([t[case,c,n,key("1")]/t[case,c,n,key("0")]
                           for c in ("2","3") if cpu in (c,"all") for n in range(12)])
            vals=sum(by,[])
            ctx=list(map(median,by))
            w.writerow([case,g,cpu,round(median(vals),4),sum(x<1 for x in vals),
                        len(vals),round(min(ctx),4),round(max(ctx),4)])
