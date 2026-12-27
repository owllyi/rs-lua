"""Summarise dynamic dispatch counts. No time weighting."""
import sys
from collections import defaultdict
rows = defaultdict(dict)
for line in sys.stdin:
    case,mode,*xs=line.split()
    rows[mode][case]=list(map(int,xs))
def stats(row):
    inside,outside,_,*bins=row
    total=inside+outside
    n=sum(bins)
    def q(f):
        for i in range(1,33):
            if sum(bins[:i])>=f*n:return i
    return [total,round(100*inside/total,2),round(inside/max(n,1),2),
            q(.5),q(.95),round(100*sum(i*b for i,b in enumerate(bins,1) if i>=8)/total,2),
            round(1000*n/total,2),round(3.6477*inside/max(1,n),2)]
for mode,group in rows.items():
    total=list(map(sum,zip(*group.values())))
    if mode=='exits':
        print(sorted(enumerate(total), key=lambda x:-x[1])[:15])
    else:
        print(mode,*stats(total))
for case,row in rows['current'].items():
    print(case,*stats(row))
