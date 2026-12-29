"""Validate the full measurement grid and print paired CPU ratios."""
import argparse
import csv
import json
import math
import statistics
import sys
from pathlib import Path

def read(root):
    meta=json.loads((root/"meta.json").read_text())
    data={}
    checks={}
    with (root/"time.csv").open(newline="") as f:
        for row in csv.DictReader(f):
            case=row["case"]
            key=(int(row["batch"]),int(row["round"]),case,row["host"])
            values=(int(row["reps"]),row["warm"],row["checksum"])
            ms=float(row["ms"])
            if key in data or ms<=0 or not math.isfinite(ms) or values[0]<1:
                raise ValueError(("invalid sample",key))
            if checks.setdefault(case,values)!=values:
                raise ValueError(("mismatched workload or result",key))
            data[key]=ms
    expected={(b,r,c,h) for b in range(len(meta["cpus"])) for r in range(meta["rounds"])
              for c in meta["cases"] for h in meta["hosts"]}
    if set(data)!=expected:
        raise ValueError("missing or unexpected samples")
    return meta,data

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root",type=Path)
    parser.add_argument("--reference")
    args=parser.parse_args()
    meta,data=read(args.root)
    ref=args.reference or next(iter(meta["hosts"]))
    if ref not in meta["hosts"]: parser.error("unknown reference")
    w=csv.writer(sys.stdout,lineterminator="\n")
    w.writerow("batch level name host reference ratio".split())
    batches=list(range(len(meta["cpus"])))
    for label,bset in [(str(b),[b]) for b in batches]+[("all",batches)]:
        for h in meta["hosts"]:
            if h==ref: continue
            groups={}
            def emit(level,name,value):
                w.writerow([label,level,name,h,ref,round(value,5)])
            for case,g in meta["cases"].items():
                ratio=statistics.median(data[b,r,case,h]/data[b,r,case,ref]
                                        for b in bset for r in range(meta["rounds"]))
                groups.setdefault(g,[]).append(ratio)
                emit("case",case,ratio)
            scores=[]
            for g,values in groups.items():
                score=statistics.geometric_mean(values)
                emit("group",g,score)
                if g not in ("libraries","stress"): scores.append(score)
            emit("total","core",statistics.geometric_mean(scores))
            if "libraries" in groups:
                emit("total","extended",statistics.geometric_mean(scores+[
                    statistics.geometric_mean(groups["libraries"])]))
if __name__=="__main__":
    main()
