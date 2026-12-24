"""Run with the path to 5a6f6dc benchmarks/lua-suite. No third party packages."""
import csv,random,statistics,sys
from pathlib import Path
sys.path.insert(0,sys.argv[1])
from report import read
root=Path(__file__).resolve().parent
gm=statistics.geometric_mean
med=statistics.median

def compare(folder):
    meta,data=read(root/folder)
    names=list(meta["hosts"])
    groups=meta["cases"]
    batches=range(len(meta["cpus"]))
    rounds=meta["rounds"]
    ids=[list(range(i*rounds,(i+1)*rounds)) for i in batches]
    all_ids=sum(ids,[])
    cells=[(i,j) for i in batches for j in range(rounds)]
    samples={(h,k):[data[i,j,k,h] for i,j in cells] for h in names for k in groups}
    if folder in ("normal","focus"):
        assert meta["hosts"]["V6"]==meta["hosts"]["repeat"]
        refs=[(h,"V6") for h in names[2:]]+[(h,"repeat") for h in names if h not in ("C","repeat","V6")]
    else:
        refs=[("inline"+str(p),"base"+str(p)) for p in (0,16,32,48)]
    rng=random.Random(67001)
    draws=[sum((rng.choices(batch,k=rounds) for batch in ids),[]) for _ in range(2000)]
    with (root/(folder+"-stats.csv")).open("w",newline="") as out:
        w=csv.writer(out,lineterminator="\n")
        w.writerow(["host","ref","case",*["batch"+str(i+1) for i in batches],"all","lo","hi"])
        for h,ref in refs+[(h,"C") for h in names[1:]]:
            pairs={k:[x/y for x,y in zip(samples[h,k],samples[ref,k])] for k in groups}
            def reduce(idx):
                vals={k:med(v[i] for i in idx) for k,v in pairs.items()}
                parts={}
                for k,g in groups.items():
                    if g!="stress": parts.setdefault(g,[]).append(vals[k])
                vals["extended"]=gm(gm(a) for a in parts.values())
                vals["core"]=gm(gm(a) for g,a in parts.items() if g!="libraries")
                return vals
            point=[reduce(idx) for idx in ids+[all_ids]]
            boot=[reduce(idx) for idx in draws] if ref!="C" else []
            for k in point[-1]:
                distribution=sorted(r[k] for r in boot)
                bounds=[round(distribution[i],6) for i in (49,1949)] if boot else ["",""]
                w.writerow([h,ref,k,*[round(v[k],6) for v in point],*bounds])
for folder in sys.argv[2:]:
    compare(folder)
